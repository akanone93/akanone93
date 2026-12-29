-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Containers (MOV-080): the confirmed number, total and root, and each item with its path. The
-- hash tree is that of RFC 6962. The database takes an item only while its path leads to the root.

CREATE TABLE movement.container (
    id uuid PRIMARY KEY,
    root bytea NOT NULL CHECK (octet_length(root) = 32),
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    count integer NOT NULL CHECK (count > 0),
    total bigint NOT NULL CHECK (total > 0),
    kept_ms bigint NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.container', 'history');

CREATE TABLE movement.container_item (
    container_id uuid NOT NULL REFERENCES movement.container (id),
    n integer NOT NULL CHECK (n > 0),
    amount bigint NOT NULL CHECK (amount > 0),
    leaf bytea NOT NULL,
    path bytea NOT NULL CHECK (octet_length(path) % 32 = 0),
    state text NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting', 'taken', 'refused')),
    reason text CHECK (reason ~ '^WLT-[0-9]{4}$'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (container_id, n),
    CONSTRAINT container_item_reason CHECK ((state = 'refused') = (reason IS NOT NULL))
);
SELECT kit.keep('movement.container_item', 'state');

CREATE FUNCTION movement.leads(
    p_leaf bytea, p_index bigint, p_size bigint, p_path bytea, p_root bytea)
RETURNS boolean LANGUAGE plpgsql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    at bigint := p_index;
    last bigint := p_size - 1;
    reached bytea := sha256('\x00'::bytea || p_leaf);
    other bytea;
BEGIN
    IF p_index < 0 OR p_index >= p_size OR octet_length(p_path) % 32 <> 0 THEN
        RETURN false;
    END IF;
    FOR step IN 0 .. octet_length(p_path) / 32 - 1 LOOP
        IF last = 0 THEN
            RETURN false;
        END IF;
        other := substring(p_path FROM step * 32 + 1 FOR 32);
        IF at % 2 = 1 OR at = last THEN
            reached := sha256('\x01'::bytea || other || reached);
            WHILE at % 2 = 0 AND at <> 0 LOOP
                at := at / 2;
                last := last / 2;
            END LOOP;
        ELSE
            reached := sha256('\x01'::bytea || reached || other);
        END IF;
        at := at / 2;
        last := last / 2;
    END LOOP;
    RETURN last = 0 AND reached = p_root;
END;
$$;

-- All or nothing: every item is the one of its number and leads to the root, and number and sum
-- are the confirmed ones. A repeat of the same container answers false.
CREATE FUNCTION movement.keep_container(
    p_id uuid, p_currency text, p_count integer, p_total bigint, p_root bytea,
    p_leaves bytea[], p_paths bytea[], p_now bigint)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    item json;
    worth text;
    summed numeric := 0;
BEGIN
    IF cardinality(p_leaves) IS DISTINCT FROM p_count
        OR cardinality(p_paths) IS DISTINCT FROM p_count THEN
        RAISE EXCEPTION 'container_count';
    END IF;
    INSERT INTO movement.container (id, root, currency, count, total, kept_ms)
    VALUES (p_id, p_root, p_currency, p_count, p_total, p_now) ON CONFLICT (id) DO NOTHING;
    IF NOT FOUND THEN
        PERFORM FROM movement.container AS c WHERE c.id = p_id AND c.root = p_root
            AND c.currency = p_currency AND c.count = p_count AND c.total = p_total;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'container_other';
        END IF;
        RETURN false;
    END IF;
    FOR nth IN 1 .. p_count LOOP
        item := convert_from(p_leaves[nth], 'UTF8')::json;
        worth := item ->> 'amount';
        IF (SELECT count(*) <> 6 OR count(DISTINCT k) <> 6 FROM json_object_keys(item) AS k)
            OR item ->> 'n' IS DISTINCT FROM nth::text
            OR item ->> 'currency' IS DISTINCT FROM p_currency
            OR worth IS NULL OR worth !~ '^[1-9][0-9]{0,17}$' THEN
            RAISE EXCEPTION 'container_item';
        END IF;
        IF movement.leads(p_leaves[nth], nth - 1, p_count, p_paths[nth], p_root) IS NOT TRUE THEN
            RAISE EXCEPTION 'container_root';
        END IF;
        summed := summed + worth::bigint;
    END LOOP;
    IF summed <> p_total THEN
        RAISE EXCEPTION 'container_total';
    END IF;
    INSERT INTO movement.container_item (container_id, n, amount, leaf, path)
    SELECT p_id, u.n, (convert_from(u.leaf, 'UTF8')::json ->> 'amount')::bigint, u.leaf, u.path
    FROM unnest(p_leaves, p_paths) WITH ORDINALITY AS u (leaf, path, n);
    RETURN true;
END;
$$;

-- One item, once. An item that no longer leads to the root is refused (MOV-080/a); the others
-- are not touched. Nothing for an item that is not waiting.
CREATE FUNCTION movement.take_item(p_id uuid, p_n integer)
RETURNS text LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    kept movement.container_item;
    whole movement.container;
    fits boolean;
BEGIN
    SELECT * INTO kept FROM movement.container_item AS i
        WHERE i.container_id = p_id AND i.n = p_n AND i.state = 'waiting' FOR UPDATE;
    IF NOT FOUND THEN
        RETURN NULL;
    END IF;
    SELECT * INTO STRICT whole FROM movement.container AS c WHERE c.id = p_id;
    fits := movement.leads(kept.leaf, p_n - 1, whole.count, kept.path, whole.root)
        AND convert_from(kept.leaf, 'UTF8')::json ->> 'amount' = kept.amount::text;
    UPDATE movement.container_item AS i
        SET state = CASE WHEN fits THEN 'taken' ELSE 'refused' END,
            reason = CASE WHEN fits THEN NULL ELSE 'WLT-1114' END
        WHERE i.container_id = p_id AND i.n = p_n;
    RETURN CASE WHEN fits THEN 'taken' ELSE 'refused' END;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.container, movement.container_item FROM movement_write;
REVOKE EXECUTE ON FUNCTION
    movement.leads(bytea, bigint, bigint, bytea, bytea),
    movement.keep_container(uuid, text, integer, bigint, bytea, bytea[], bytea[], bigint),
    movement.take_item(uuid, integer) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.keep_container(uuid, text, integer, bigint, bytea, bytea[], bytea[], bigint),
    movement.take_item(uuid, integer) TO movement_write;

-- MOV-063: what the daily check lists raises the alarm `stranded`.
ALTER TABLE movement.alert DROP CONSTRAINT alert_kind_check;
ALTER TABLE movement.alert ADD CONSTRAINT alert_kind_check CHECK (kind IN
    ('unknown', 'deadline', 'contradiction', 'mismatch', 'ended', 'behind', 'stranded'));
CREATE INDEX movement_unfinished ON movement.movement (created_ms, id)
    WHERE state NOT IN ('completed', 'refused', 'failed', 'cancelled', 'expired');
