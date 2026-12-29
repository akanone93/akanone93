-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- What several persons of a company confirm: its mandates (MOV-056) and its containers, of which
-- each item is one movement (MOV-080, MOV-081). A company approval is used for one thing alone,
-- each person and each key counts once, and an item is carried out once, as it was confirmed.

-- A mandate for a company. Without a rule one person is enough, which the directory has said.
CREATE TABLE movement.mandate_company (
    mandate_id uuid PRIMARY KEY REFERENCES movement.mandate (id),
    person text NOT NULL CHECK (person ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    rule text CHECK (length(rule) BETWEEN 1 AND 100),
    approvers integer NOT NULL CHECK (approvers BETWEEN 0 AND 20),
    until_ms bigint NOT NULL,
    agreed_ms bigint,
    cause_id uuid NOT NULL,
    CONSTRAINT mandate_company_rule CHECK ((rule IS NULL) = (approvers = 0))
);
SELECT kit.keep('movement.mandate_company', 'state');

ALTER TABLE movement.container_item DROP CONSTRAINT container_item_state_check;
ALTER TABLE movement.container_item ADD CONSTRAINT container_item_state_check
    CHECK (state IN ('waiting', 'taken', 'refused', 'cancelled'));

-- The container as it is paid: by which company, from which wallet, with which movement.
CREATE TABLE movement.container_order (
    container_id uuid PRIMARY KEY REFERENCES movement.container (id),
    movement_id uuid NOT NULL UNIQUE REFERENCES movement.movement (id),
    party text NOT NULL,
    source uuid NOT NULL,
    content_hash bytea NOT NULL CHECK (octet_length(content_hash) = 32),
    until_ms bigint NOT NULL,
    stopped_ms bigint,
    closed_ms bigint,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.container_order', 'state');
CREATE INDEX container_open ON movement.container_order (container_id) WHERE closed_ms IS NULL;
CREATE INDEX container_item_waiting ON movement.container_item (container_id, n)
    WHERE state = 'waiting';

-- What an item becomes. The leaf names the receiver in words, this the endpoint.
CREATE TABLE movement.item_plan (
    container_id uuid NOT NULL,
    n integer NOT NULL,
    movement_type text NOT NULL CHECK (movement_type ~ '^[a-z0-9_]{1,40}$'),
    destination uuid NOT NULL,
    reference text CHECK (length(reference) BETWEEN 1 AND 100),
    cause_id uuid NOT NULL,
    PRIMARY KEY (container_id, n),
    FOREIGN KEY (container_id, n) REFERENCES movement.container_item (container_id, n)
);
SELECT kit.keep('movement.item_plan', 'history');

CREATE TABLE movement.quote_item (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    container_id uuid NOT NULL,
    n integer NOT NULL,
    cause_id uuid NOT NULL,
    FOREIGN KEY (container_id, n) REFERENCES movement.item_plan (container_id, n)
);
SELECT kit.keep('movement.quote_item', 'history');

CREATE TABLE movement.item_run (
    container_id uuid NOT NULL,
    n integer NOT NULL,
    movement_id uuid NOT NULL UNIQUE REFERENCES movement.movement (id),
    cause_id uuid NOT NULL,
    PRIMARY KEY (container_id, n),
    FOREIGN KEY (container_id, n) REFERENCES movement.item_plan (container_id, n)
);
SELECT kit.keep('movement.item_run', 'history');

CREATE TABLE movement.company_approval (
    approval_id uuid PRIMARY KEY,
    mandate_id uuid REFERENCES movement.mandate_company (mandate_id),
    container_id uuid REFERENCES movement.container_order (container_id),
    party text NOT NULL CHECK (party ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    phone_key text NOT NULL CHECK (length(phone_key) BETWEEN 1 AND 200),
    content_hash bytea NOT NULL,
    at_ms bigint NOT NULL,
    cause_id uuid NOT NULL,
    CONSTRAINT company_approval_one CHECK ((mandate_id IS NULL) <> (container_id IS NULL)),
    CONSTRAINT company_approval_mandate UNIQUE (mandate_id, party),
    CONSTRAINT company_approval_container UNIQUE (container_id, party),
    CONSTRAINT company_approval_mandate_key UNIQUE (mandate_id, phone_key),
    CONSTRAINT company_approval_container_key UNIQUE (container_id, phone_key)
);
SELECT kit.keep('movement.company_approval', 'history');

CREATE FUNCTION movement.guard_company_approval() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d movement.mandate%ROWTYPE;
    asked bytea;
BEGIN
    IF NEW.mandate_id IS NOT NULL THEN
        SELECT * INTO d FROM movement.mandate WHERE id = NEW.mandate_id FOR UPDATE;
        asked := CASE WHEN d.state = 'waiting' AND NOT EXISTS (
            SELECT FROM movement.mandate_company AS c
            WHERE c.mandate_id = d.id AND c.agreed_ms IS NOT NULL) THEN d.content_hash END;
    ELSE
        SELECT o.content_hash INTO asked FROM movement.container_order AS o
            JOIN movement.movement AS m ON m.id = o.movement_id AND m.state = 'received'
            WHERE o.container_id = NEW.container_id;
    END IF;
    IF asked IS DISTINCT FROM NEW.content_hash
        OR EXISTS (SELECT FROM movement.movement AS m WHERE m.approval_id = NEW.approval_id)
        OR EXISTS (SELECT FROM movement.approval AS a WHERE a.approval_id = NEW.approval_id)
        OR EXISTS (SELECT FROM movement.mandate AS x WHERE x.approval_id = NEW.approval_id
            AND x.id IS DISTINCT FROM NEW.mandate_id)
    THEN
        RAISE EXCEPTION 'no such approval' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER a_guard BEFORE INSERT ON movement.company_approval
    FOR EACH ROW EXECUTE FUNCTION movement.guard_company_approval();
ALTER TABLE movement.company_approval ENABLE ALWAYS TRIGGER a_guard;

-- And the other way round: what a company has used is used.
CREATE FUNCTION movement.guard_fresh_approval() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM movement.company_approval AS c WHERE c.approval_id = NEW.approval_id)
    THEN
        RAISE EXCEPTION 'the approval is used' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER f_fresh BEFORE INSERT ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_fresh_approval();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER f_fresh;
CREATE TRIGGER f_fresh BEFORE INSERT ON movement.approval
    FOR EACH ROW EXECUTE FUNCTION movement.guard_fresh_approval();
ALTER TABLE movement.approval ENABLE ALWAYS TRIGGER f_fresh;
CREATE TRIGGER f_fresh BEFORE INSERT ON movement.mandate
    FOR EACH ROW EXECUTE FUNCTION movement.guard_fresh_approval();
ALTER TABLE movement.mandate ENABLE ALWAYS TRIGGER f_fresh;

-- A mandate of a company is agreed once, by enough persons, and works only then.
CREATE FUNCTION movement.guard_agreed() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_TABLE_NAME = 'mandate' THEN
        IF NEW.state = 'active' AND OLD.state <> 'active'
            AND EXISTS (SELECT FROM movement.mandate_company AS c
                WHERE c.mandate_id = NEW.id AND c.agreed_ms IS NULL)
        THEN
            RAISE EXCEPTION 'the company has not agreed' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    IF (NEW.mandate_id, NEW.person, NEW.rule, NEW.approvers, NEW.until_ms)
            IS DISTINCT FROM (OLD.mandate_id, OLD.person, OLD.rule, OLD.approvers, OLD.until_ms)
        OR OLD.agreed_ms IS NOT NULL OR NEW.agreed_ms IS NULL OR NEW.agreed_ms >= NEW.until_ms
        OR (SELECT count(*) FROM movement.company_approval AS a
            WHERE a.mandate_id = NEW.mandate_id) <= NEW.approvers
    THEN
        RAISE EXCEPTION 'too few persons have agreed' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER b_agreed BEFORE UPDATE ON movement.mandate
    FOR EACH ROW EXECUTE FUNCTION movement.guard_agreed();
ALTER TABLE movement.mandate ENABLE ALWAYS TRIGGER b_agreed;
CREATE TRIGGER a_agreed BEFORE UPDATE ON movement.mandate_company
    FOR EACH ROW EXECUTE FUNCTION movement.guard_agreed();
ALTER TABLE movement.mandate_company ENABLE ALWAYS TRIGGER a_agreed;

-- The first person and the need for others, in the transaction that keeps the mandate. False if
-- the same ID was kept with other persons or another rule.
CREATE FUNCTION movement.put_company(
    p_mandate uuid, p_person text, p_rule text, p_approvers integer, p_until bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO movement.mandate_company (mandate_id, person, rule, approvers, until_ms)
    SELECT d.id, p_person, p_rule, p_approvers, p_until FROM movement.mandate AS d
        WHERE d.id = p_mandate AND d.state = 'waiting' ON CONFLICT (mandate_id) DO NOTHING;
    RETURN EXISTS (SELECT FROM movement.mandate_company AS c WHERE c.mandate_id = p_mandate
        AND (c.person, c.rule, c.approvers, c.until_ms)
            IS NOT DISTINCT FROM (p_person, p_rule, p_approvers, p_until));
END;
$$;

-- Each approval once; a repeat changes nothing. True if exactly these stand there now.
CREATE FUNCTION movement.put_approvals(
    p_mandate uuid, p_container uuid, p_ids uuid[], p_parties text[], p_keys text[],
    p_hash bytea)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO movement.company_approval
        (approval_id, mandate_id, container_id, party, phone_key, content_hash, at_ms)
    SELECT u.id, p_mandate, p_container, u.party, u.phone_key, p_hash, movement.db_ms()
        FROM unnest(p_ids, p_parties, p_keys) AS u (id, party, phone_key)
        WHERE NOT EXISTS (SELECT FROM movement.company_approval AS a WHERE a.approval_id = u.id);
    RETURN NOT EXISTS (SELECT FROM unnest(p_ids, p_parties, p_keys) AS u (id, party, phone_key)
        WHERE NOT EXISTS (SELECT FROM movement.company_approval AS a WHERE a.approval_id = u.id
            AND (a.mandate_id, a.container_id, a.party, a.phone_key, a.content_hash)
                IS NOT DISTINCT FROM (p_mandate, p_container, u.party, u.phone_key, p_hash)));
END;
$$;

-- `agreed`, `known`, `late`, `missing`, or `ended` for a mandate that no longer waits.
CREATE FUNCTION movement.agree_mandate(p_mandate uuid, p_now bigint) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    kept text;
    c movement.mandate_company%ROWTYPE;
BEGIN
    SELECT d.state INTO kept FROM movement.mandate AS d WHERE d.id = p_mandate FOR UPDATE;
    SELECT * INTO c FROM movement.mandate_company AS x WHERE x.mandate_id = p_mandate FOR UPDATE;
    IF c.mandate_id IS NULL OR kept = 'ended' THEN
        RETURN 'ended';
    ELSIF c.agreed_ms IS NOT NULL THEN
        RETURN 'known';
    ELSIF p_now >= c.until_ms THEN
        RETURN 'late';
    ELSIF (SELECT count(*) FROM movement.company_approval AS a WHERE a.mandate_id = p_mandate)
        <= c.approvers
    THEN
        RETURN 'missing';
    END IF;
    UPDATE movement.mandate_company SET agreed_ms = p_now WHERE mandate_id = p_mandate;
    RETURN 'agreed';
END;
$$;

-- `declined`, `known` for one that has ended, or `unknown` for one that does not wait for its
-- company. Under the lock of the mandate, so that of a decline and an agreement one wins.
CREATE FUNCTION movement.decline_mandate(p_mandate uuid) RETURNS text
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    kept text;
BEGIN
    SELECT d.state INTO kept FROM movement.mandate AS d WHERE d.id = p_mandate FOR UPDATE;
    IF NOT EXISTS (SELECT FROM movement.mandate_company AS c WHERE c.mandate_id = p_mandate
        AND (kept = 'ended' OR c.agreed_ms IS NULL))
    THEN
        RETURN 'unknown';
    ELSIF kept = 'ended' THEN
        RETURN 'known';
    END IF;
    UPDATE movement.mandate SET state = 'ended', etag = etag + 1 WHERE id = p_mandate;
    RETURN 'declined';
END;
$$;

-- p_ids: container, movement, quote, approval that stands for it, key, source. The container is
-- kept already; its movement is begun here and stays `authorised` while its items are paid. True
-- if it is new.
CREATE FUNCTION movement.order_container(
    p_ids uuid[], p_reference text, p_party text, p_hash bytea, p_until bigint,
    p_types text[], p_destinations uuid[], p_references text[],
    p_approvals uuid[], p_parties text[], p_keys text[], p_now bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    c movement.container%ROWTYPE;
BEGIN
    SELECT * INTO STRICT c FROM movement.container AS x WHERE x.id = p_ids[1] FOR UPDATE;
    IF EXISTS (SELECT FROM movement.container_order AS o WHERE o.container_id = c.id) THEN
        IF NOT EXISTS (SELECT FROM movement.container_order AS o WHERE o.container_id = c.id
            AND (o.party, o.source, o.content_hash) = (p_party, p_ids[6], p_hash))
        THEN
            RAISE EXCEPTION 'container_other';
        END IF;
        RETURN false;
    END IF;
    IF p_now >= p_until OR cardinality(p_types) <> c.count
        OR cardinality(p_destinations) <> c.count OR cardinality(p_references) <> c.count
        OR coalesce(cardinality(p_approvals), 0) = 0
    THEN
        RAISE EXCEPTION 'no such container' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO movement.quote (id, movement_type, definition_version, party, session_id,
        device, channel, source, destination, destination_party, currency, amount, received,
        total, fee, tax, charge_codes, charge_amounts, charge_payers, approval_level,
        content_hash, created_ms, expires_ms)
    VALUES (p_ids[3], 'bulk_payment', 1, p_party, c.id, 'business', 'system', p_ids[6], c.id,
        p_party, c.currency, c.total, c.total, c.total, 0, 0, '{}', '{}', '{}', 'approve_plus',
        p_hash, p_now, p_until);
    INSERT INTO movement.movement (id, reference, movement_type, definition_version, state,
        principal, idempotency_key, request_hash, quote_id, party, device, channel, source,
        destination, destination_party, currency, amount, received, total, fee, tax,
        charge_codes, charge_amounts, charge_payers, approval_id, approval_hash, created_ms)
    VALUES (p_ids[2], p_reference, 'bulk_payment', 1, 'received', 'module:business', p_ids[5],
        p_hash, p_ids[3], p_party, 'business', 'system', p_ids[6], c.id, p_party, c.currency,
        c.total, c.total, c.total, 0, 0, '{}', '{}', '{}', p_ids[4], p_hash, p_now);
    INSERT INTO movement.container_order
        (container_id, movement_id, party, source, content_hash, until_ms)
    VALUES (c.id, p_ids[2], p_party, p_ids[6], p_hash, p_until);
    INSERT INTO movement.item_plan (container_id, n, movement_type, destination, reference)
    SELECT c.id, u.n, u.kind, u.destination, u.reference
        FROM unnest(p_types, p_destinations, p_references) WITH ORDINALITY
            AS u (kind, destination, reference, n);
    IF NOT movement.put_approvals(NULL, c.id, p_approvals, p_parties, p_keys, p_hash) THEN
        RAISE EXCEPTION 'no such approval' USING ERRCODE = 'check_violation';
    END IF;
    PERFORM movement.step(p_ids[2], 'received', 'checking', NULL, p_now);
    PERFORM movement.step(p_ids[2], 'checking', 'authorised', NULL, p_now);
    RETURN true;
END;
$$;

-- What an item becomes, with its leaf; its row is held until the transaction ends. Nothing for
-- an item that no longer waits. One that does not lead to the root is refused here.
CREATE FUNCTION movement.begin_item(p_container uuid, p_n integer,
    OUT fits boolean, OUT leaf text, OUT movement_type text, OUT destination uuid,
    OUT reference text, OUT party text, OUT source uuid, OUT currency text, OUT amount bigint)
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM FROM movement.container_order AS o
        WHERE o.container_id = p_container AND o.closed_ms IS NULL FOR SHARE;
    IF NOT FOUND THEN
        RETURN;
    END IF;
    fits := movement.take_item(p_container, p_n) = 'taken';
    SELECT convert_from(i.leaf, 'UTF8'), p.movement_type, p.destination, p.reference, o.party,
            o.source, c.currency, i.amount
        INTO leaf, movement_type, destination, reference, party, source, currency, amount
        FROM movement.item_plan AS p
        JOIN movement.container_item AS i ON i.container_id = p.container_id AND i.n = p.n
        JOIN movement.container_order AS o ON o.container_id = p.container_id
        JOIN movement.container AS c ON c.id = p.container_id
        WHERE p.container_id = p_container AND p.n = p_n;
END;
$$;

-- Ties a quote to its item and answers the hash of the content of the quote.
CREATE FUNCTION movement.bind_item(p_quote uuid, p_container uuid, p_n integer) RETURNS bytea
LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.quote_item (quote_id, container_id, n)
        VALUES (p_quote, p_container, p_n);
    SELECT q.content_hash FROM movement.quote AS q WHERE q.id = p_quote;
$$;

-- What cannot be begun is refused for good; the others go on (MOV-081).
CREATE FUNCTION movement.refuse_item(p_container uuid, p_n integer, p_reason text) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE movement.container_item AS i SET state = 'refused', reason = p_reason
        WHERE i.container_id = p_container AND i.n = p_n AND i.state = 'waiting';
    RETURN FOUND;
END;
$$;

-- A movement of a container is one of its items, exactly as it was confirmed, once.
CREATE FUNCTION movement.guard_item() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    bound movement.quote_item%ROWTYPE;
BEGIN
    IF NEW.movement_type = 'bulk_payment' THEN
        RETURN NULL;
    END IF;
    SELECT * INTO bound FROM movement.quote_item AS q WHERE q.quote_id = NEW.quote_id;
    IF NOT FOUND THEN
        IF NEW.device = 'business' THEN
            RAISE EXCEPTION 'no item of a container' USING ERRCODE = 'check_violation';
        END IF;
        RETURN NULL;
    END IF;
    IF NOT EXISTS (SELECT FROM movement.item_plan AS p
        JOIN movement.container_item AS i ON i.container_id = p.container_id AND i.n = p.n
        JOIN movement.container_order AS o ON o.container_id = p.container_id
        JOIN movement.container AS c ON c.id = p.container_id
        WHERE p.container_id = bound.container_id AND p.n = bound.n AND i.state = 'taken'
            AND o.closed_ms IS NULL AND o.stopped_ms IS NULL
            AND (NEW.movement_type, NEW.destination, NEW.amount, NEW.currency, NEW.party,
                NEW.source) = (p.movement_type, p.destination, i.amount, c.currency, o.party,
                o.source))
    THEN
        RAISE EXCEPTION 'this is not the item' USING ERRCODE = 'check_violation';
    END IF;
    INSERT INTO movement.item_run (container_id, n, movement_id)
        VALUES (bound.container_id, bound.n, NEW.id);
    RETURN NULL;
END;
$$;
CREATE TRIGGER g_item AFTER INSERT ON movement.movement
    FOR EACH ROW EXECUTE FUNCTION movement.guard_item();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER g_item;

-- MOV-081: an item that is taken has its movement when the transaction ends, so none is lost.
CREATE FUNCTION movement.guard_taken() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'taken'
        AND EXISTS (SELECT FROM movement.container_order AS o
            WHERE o.container_id = NEW.container_id)
        AND NOT EXISTS (SELECT FROM movement.item_run AS r
            WHERE r.container_id = NEW.container_id AND r.n = NEW.n)
    THEN
        RAISE EXCEPTION 'an item was taken without its movement' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER b_taken AFTER UPDATE ON movement.container_item
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION movement.guard_taken();
ALTER TABLE movement.container_item ENABLE ALWAYS TRIGGER b_taken;

-- What waits is never sent (BUS-045). Nothing for a container that the company does not have.
CREATE FUNCTION movement.stop_container(p_movement uuid, p_party text, p_now bigint)
RETURNS uuid LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    o movement.container_order%ROWTYPE;
BEGIN
    SELECT * INTO o FROM movement.container_order AS x
        WHERE x.movement_id = p_movement AND x.party = p_party FOR UPDATE;
    IF FOUND AND o.closed_ms IS NULL AND o.stopped_ms IS NULL THEN
        UPDATE movement.container_order SET stopped_ms = p_now WHERE container_id = o.container_id;
        UPDATE movement.container_item SET state = 'cancelled'
            WHERE container_id = o.container_id AND state = 'waiting';
    END IF;
    RETURN o.container_id;
END;
$$;

-- The container ends when nothing waits and every movement of it is final.
CREATE FUNCTION movement.close_container(p_container uuid, p_now bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    o movement.container_order%ROWTYPE;
    ran boolean;
BEGIN
    SELECT * INTO o FROM movement.container_order AS x WHERE x.container_id = p_container
        FOR UPDATE;
    IF NOT FOUND OR o.closed_ms IS NOT NULL
        OR EXISTS (SELECT FROM movement.container_item AS i
            WHERE i.container_id = p_container AND i.state = 'waiting')
        OR EXISTS (SELECT FROM movement.item_run AS r JOIN movement.movement AS m
            ON m.id = r.movement_id WHERE r.container_id = p_container AND m.final_ms IS NULL)
    THEN
        RETURN false;
    END IF;
    ran := EXISTS (SELECT FROM movement.item_run AS r WHERE r.container_id = p_container);
    PERFORM movement.step(o.movement_id, 'authorised',
        CASE WHEN o.stopped_ms IS NOT NULL AND NOT ran THEN 'cancelled' ELSE 'completed' END,
        NULL, p_now);
    UPDATE movement.container_order SET closed_ms = p_now WHERE container_id = p_container;
    RETURN true;
END;
$$;

-- Who has confirmed a movement: for a company the persons, never the company. A key that ended
-- stops the items of a container; a mandate rests on the persons alone.
CREATE OR REPLACE FUNCTION movement.note_confirmer() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    confirmed bigint;
BEGIN
    INSERT INTO movement.confirmer (movement_id, party, phone_key, at_ms)
    SELECT NEW.id, a.party, CASE WHEN a.container_id IS NOT NULL THEN a.phone_key END, a.at_ms
        FROM movement.company_approval AS a
        WHERE a.container_id = (SELECT q.container_id FROM movement.quote_item AS q
                WHERE q.quote_id = NEW.quote_id)
            OR a.mandate_id = (SELECT l.mandate_id FROM movement.quote_mandate AS l
                WHERE l.quote_id = NEW.quote_id);
    IF FOUND THEN
        RETURN NULL;
    END IF;
    SELECT s.at_ms INTO confirmed FROM movement.quote_mandate AS l
        JOIN movement.mandate_seen AS s ON s.mandate_id = l.mandate_id
        WHERE l.quote_id = NEW.quote_id;
    IF FOUND THEN
        INSERT INTO movement.confirmer (movement_id, party, at_ms)
        VALUES (NEW.id, NEW.party, confirmed);
    ELSE
        INSERT INTO movement.confirmer (movement_id, party, session_id, phone_key, at_ms)
        SELECT NEW.id, NEW.party, q.session_id, k.phone_key, movement.db_ms()
            FROM movement.quote AS q LEFT JOIN movement.quote_key AS k ON k.quote_id = q.id
            WHERE q.id = NEW.quote_id;
    END IF;
    RETURN NULL;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.mandate_company, movement.container_order,
    movement.item_plan, movement.quote_item, movement.item_run, movement.company_approval
    FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.put_company(uuid, text, text, integer, bigint),
    movement.put_approvals(uuid, uuid, uuid[], text[], text[], bytea),
    movement.agree_mandate(uuid, bigint), movement.decline_mandate(uuid),
    movement.order_container(uuid[], text, text, bytea, bigint, text[], uuid[], text[], uuid[],
        text[], text[], bigint),
    movement.begin_item(uuid, integer), movement.bind_item(uuid, uuid, integer),
    movement.refuse_item(uuid, integer, text), movement.stop_container(uuid, text, bigint),
    movement.close_container(uuid, bigint) TO movement_write;
