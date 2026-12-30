-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Holdings and beneficial owners, nominees and identity documents (PTY-070 to PTY-073).

CREATE TABLE party.holding (
    organisation_id uuid NOT NULL REFERENCES party.party (id),
    holder_id uuid NOT NULL REFERENCES party.party (id),
    control text NOT NULL CHECK (control IN ('share', 'other_control', 'senior_manager')),
    share integer NOT NULL CHECK (share BETWEEN 0 AND 1000000),
    evidence bytea NOT NULL,
    checked_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    cause_id uuid NOT NULL,
    PRIMARY KEY (organisation_id, holder_id, control),
    CONSTRAINT holding_not_itself CHECK (organisation_id <> holder_id)
);
CREATE INDEX holding_by_holder ON party.holding (holder_id);
SELECT kit.keep('party.holding', 'passing');

-- The persons whose direct and indirect share reaches the threshold, and those named for
-- control or as senior manager. Exact numbers; a chain is followed ten organisations deep.
CREATE FUNCTION party.beneficial_owners(p_organisation uuid, p_threshold integer)
RETURNS TABLE (person uuid, share integer, path text, control text, checked_at text)
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    WITH RECURSIVE walk (holder, part, chain, seen) AS (
        SELECT h.holder_id, h.share::numeric, ARRAY[]::uuid[], h.checked_at
            FROM party.holding AS h
            WHERE h.organisation_id = p_organisation AND h.control = 'share'
        UNION ALL
        SELECT h.holder_id, trunc(w.part * h.share / 1000000, 6), w.chain || w.holder,
                least(w.seen, h.checked_at)
            FROM walk AS w JOIN party.holding AS h
                ON h.organisation_id = w.holder AND h.control = 'share'
            WHERE cardinality(w.chain) < 10 AND h.holder_id <> ALL (w.chain)
    )
    SELECT w.holder, floor(sum(w.part))::integer,
            (array_agg(array_to_string(w.chain, ' ') ORDER BY w.part DESC))[1], 'share',
            to_char(min(w.seen) AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
        FROM walk AS w JOIN party.party AS p ON p.id = w.holder AND p.kind = 'person'
        GROUP BY w.holder HAVING floor(sum(w.part)) >= p_threshold
    UNION ALL
    SELECT h.holder_id, h.share, '', h.control,
            to_char(h.checked_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"')
        FROM party.holding AS h
        WHERE h.organisation_id = p_organisation AND h.control <> 'share';
$$;

-- Outcomes: done, cycle, deep, no_manager, not_found. It replaces all holdings.
CREATE FUNCTION party.set_holdings(
    p_organisation uuid, p_holders uuid[], p_controls text[], p_shares integer[],
    p_evidence bytea[], p_threshold integer, p_max_depth integer) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    deepest integer;
    outcome text := 'done';
BEGIN
    -- One change of ownership at a time, so that two cannot close a cycle together.
    PERFORM pg_advisory_xact_lock(7392, 0);
    PERFORM FROM party.party AS p WHERE p.id = p_organisation AND p.kind = 'organisation'
        AND p.state <> 'erased' FOR NO KEY UPDATE;
    IF NOT FOUND OR EXISTS (SELECT FROM unnest(p_holders) AS u (id) WHERE NOT EXISTS (
            SELECT FROM party.party AS p WHERE p.id = u.id AND p.state <> 'erased'))
    THEN
        RETURN 'not_found';
    END IF;
    BEGIN
        DELETE FROM party.holding WHERE organisation_id = p_organisation;
        INSERT INTO party.holding (organisation_id, holder_id, control, share, evidence)
            SELECT p_organisation, u.* FROM unnest(p_holders, p_controls, p_shares,
                p_evidence) AS u;
        WITH RECURSIVE down (id, depth) AS (
            SELECT p_organisation, 0
            UNION
            SELECT h.holder_id, d.depth + 1 FROM down AS d
                JOIN party.holding AS h ON h.organisation_id = d.id
                WHERE d.depth <= p_max_depth
        )
        SELECT max(d.depth) INTO deepest FROM down AS d;
        IF deepest > p_max_depth THEN
            outcome := 'deep';
        ELSIF NOT EXISTS (SELECT FROM party.beneficial_owners(p_organisation, p_threshold)
                AS b WHERE b.control IN ('share', 'senior_manager'))
        THEN
            outcome := 'no_manager';
        END IF;
        IF outcome <> 'done' THEN
            RAISE EXCEPTION USING ERRCODE = 'raise_exception';
        END IF;
    EXCEPTION WHEN raise_exception THEN
        RETURN outcome;
    END;
    RETURN outcome;
END;
$$;

CREATE TABLE party.nominee (
    relation_id uuid PRIMARY KEY REFERENCES party.relation (id),
    party_id uuid NOT NULL REFERENCES party.party (id),
    place integer NOT NULL CHECK (place BETWEEN 1 AND 20),
    share integer NOT NULL CHECK (share BETWEEN 1 AND 1000000),
    relationship bytea,
    cause_id uuid NOT NULL
);
CREATE INDEX nominee_by_party ON party.nominee (party_id);
SELECT kit.keep('party.nominee', 'passing');

-- Outcomes: done, order, share, state. The shares of the nominees that have not ended never
-- add up to more than the whole.
CREATE FUNCTION party.put_nominee(
    p_relation uuid, p_place integer, p_share integer, p_relationship bytea) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    one party.relation%ROWTYPE;
    others bigint;
BEGIN
    SELECT r.* INTO one FROM party.relation AS r
        WHERE r.id = p_relation AND r.kind = 'nominee_of';
    PERFORM FROM party.party AS p WHERE p.id = one.to_party FOR NO KEY UPDATE;
    IF one.id IS NULL OR one.state = 'ended' THEN
        RETURN 'state';
    END IF;
    IF EXISTS (SELECT FROM party.nominee AS n JOIN party.relation AS r ON r.id = n.relation_id
            WHERE n.party_id = one.to_party AND n.relation_id <> p_relation
                AND r.state <> 'ended' AND n.place = p_place) THEN
        RETURN 'order';
    END IF;
    SELECT coalesce(sum(n.share), 0) INTO others
        FROM party.nominee AS n JOIN party.relation AS r ON r.id = n.relation_id
        WHERE n.party_id = one.to_party AND n.relation_id <> p_relation AND r.state <> 'ended';
    IF others + p_share > 1000000 THEN
        RETURN 'share';
    END IF;
    INSERT INTO party.nominee (relation_id, party_id, place, share, relationship)
        VALUES (p_relation, one.to_party, p_place, p_share, p_relationship)
        ON CONFLICT (relation_id) DO UPDATE SET place = excluded.place,
            share = excluded.share, relationship = excluded.relationship;
    RETURN 'done';
END;
$$;

-- The days on which something happens to a document stand in clear for the daily job; the
-- day on which it expires stands only encrypted.
CREATE TABLE party.document (
    id uuid PRIMARY KEY,
    party_id uuid NOT NULL REFERENCES party.party (id),
    type text NOT NULL CHECK (type ~ '^[A-Za-z0-9_.:/+-]{1,100}$'),
    number bytea NOT NULL,
    number_hash bytea NOT NULL CHECK (length(number_hash) = 32),
    country text NOT NULL CHECK (country ~ '^[A-Z]{2}$'),
    issued_on bytea,
    expires_on bytea,
    source text NOT NULL CHECK (source IN ('verification', 'register', 'staff', 'import')),
    verification_id text,
    image_refs bytea,
    state text NOT NULL CHECK (state IN ('valid', 'expiring', 'expired', 'replaced')),
    remind_at timestamptz,
    expired_at timestamptz,
    grace_at timestamptz,
    told_late boolean NOT NULL DEFAULT false,
    cause_id uuid NOT NULL
);
CREATE INDEX document_by_party ON party.document (party_id, type);
CREATE INDEX document_to_remind ON party.document (remind_at) WHERE state = 'valid';
CREATE INDEX document_to_expire ON party.document (expired_at)
    WHERE state IN ('valid', 'expiring');
CREATE INDEX document_to_tell ON party.document (grace_at)
    WHERE state = 'expired' AND NOT told_late;
SELECT kit.keep('party.document', 'passing');

CREATE FUNCTION party.check_document() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.party_id <> OLD.party_id OR NEW.type <> OLD.type OR (NEW.state <> OLD.state
        AND (OLD.state, NEW.state) NOT IN (('valid', 'expiring'), ('valid', 'expired'),
            ('expiring', 'expired'), ('valid', 'replaced'), ('expiring', 'replaced'),
            ('expired', 'replaced')))
    THEN
        RAISE EXCEPTION 'no such way between states' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER document_ways BEFORE UPDATE ON party.document
    FOR EACH ROW EXECUTE FUNCTION party.check_document();
ALTER TABLE party.document ENABLE ALWAYS TRIGGER document_ways;

-- Outcomes: done, not_found. An older document of the type is replaced.
CREATE FUNCTION party.add_document(
    p_id uuid, p_party uuid, p_type text, p_number bytea, p_hash bytea, p_country text,
    p_issued bytea, p_expires bytea, p_source text, p_verification text, p_images bytea,
    p_schedule text) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    zone text := split_part(p_schedule, ' ', 1);
    reminder integer := split_part(p_schedule, ' ', 2)::integer;
    grace integer := split_part(p_schedule, ' ', 3)::integer;
    day date := nullif(split_part(p_schedule, ' ', 4), '')::date;
BEGIN
    PERFORM FROM party.party AS p WHERE p.id = p_party
        AND p.state IN ('prospect', 'active', 'restricted') FOR NO KEY UPDATE;
    IF NOT FOUND THEN
        RETURN 'not_found';
    END IF;
    UPDATE party.document SET state = 'replaced'
        WHERE party_id = p_party AND type = p_type AND state <> 'replaced';
    INSERT INTO party.document (id, party_id, type, number, number_hash, country, issued_on,
            expires_on, source, verification_id, image_refs, state, remind_at, expired_at,
            grace_at)
        VALUES (p_id, p_party, p_type, p_number, p_hash, p_country, p_issued, p_expires,
            p_source, p_verification, p_images, 'valid',
            (day - reminder)::timestamp AT TIME ZONE zone,
            (day + 1)::timestamp AT TIME ZONE zone,
            (day + 1 + grace)::timestamp AT TIME ZONE zone);
    RETURN 'done';
END;
$$;

-- The daily work: each document tells once that it expires and once that it was not replaced.
CREATE FUNCTION party.advance_documents(p_now text)
RETURNS TABLE (party_id uuid, type text, event text)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
#variable_conflict use_column
BEGIN
    UPDATE party.document SET state = 'expired'
        WHERE id IN (SELECT d.id FROM party.document AS d
            WHERE d.state IN ('valid', 'expiring') AND d.expired_at <= p_now::timestamptz
            LIMIT 100 FOR UPDATE);
    RETURN QUERY UPDATE party.document AS d SET state = 'expiring'
        WHERE d.id IN (SELECT e.id FROM party.document AS e
            WHERE e.state = 'valid' AND e.remind_at <= p_now::timestamptz
            LIMIT 100 FOR UPDATE)
        RETURNING d.party_id, d.type, 'expiring'::text;
    RETURN QUERY UPDATE party.document AS d SET told_late = true
        WHERE d.id IN (SELECT e.id FROM party.document AS e
            WHERE e.state = 'expired' AND NOT e.told_late AND e.grace_at <= p_now::timestamptz
            LIMIT 100 FOR UPDATE)
        RETURNING d.party_id, d.type, 'expired'::text;
END;
$$;

-- What an erased party leaves here is deleted with its keys (PTY-016).
CREATE FUNCTION party.clear_organisation_data() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    DELETE FROM party.document WHERE party_id = NEW.id;
    DELETE FROM party.holding WHERE organisation_id = NEW.id OR holder_id = NEW.id;
    DELETE FROM party.nominee WHERE party_id = NEW.id;
    RETURN NULL;
END;
$$;
CREATE TRIGGER party_clear_organisation AFTER UPDATE ON party.party
    FOR EACH ROW WHEN (NEW.state = 'erased')
    EXECUTE FUNCTION party.clear_organisation_data();
ALTER TABLE party.party ENABLE ALWAYS TRIGGER party_clear_organisation;

REVOKE INSERT, UPDATE, DELETE ON party.holding, party.nominee, party.document
    FROM party_write;
REVOKE EXECUTE ON FUNCTION party.beneficial_owners(uuid, integer),
    party.set_holdings(uuid, uuid[], text[], integer[], bytea[], integer, integer),
    party.put_nominee(uuid, integer, integer, bytea),
    party.add_document(uuid, uuid, text, bytea, bytea, text, bytea, bytea, text, text, bytea,
        text),
    party.advance_documents(text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION party.beneficial_owners(uuid, integer),
    party.set_holdings(uuid, uuid[], text[], integer[], bytea[], integer, integer),
    party.put_nominee(uuid, integer, integer, bytea),
    party.add_document(uuid, uuid, text, bytea, bytea, text, bytea, bytea, text, text, bytea,
        text),
    party.advance_documents(text) TO party_write;
GRANT EXECUTE ON FUNCTION party.beneficial_owners(uuid, integer) TO party_read;
