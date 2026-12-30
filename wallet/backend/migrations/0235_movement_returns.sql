-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Returns (MOV-045) and the sum of what is given back of one movement (MOV-044). The sum row is
-- shared by everything that gives back; the database holds it under what the receiver got.

ALTER TABLE movement.incoming DROP CONSTRAINT incoming_why_check,
    ADD CONSTRAINT incoming_why_check CHECK (why IN
        ('receiver', 'closed', 'blocked', 'type', 'screening', 'limit', 'above'));

CREATE TABLE movement.given_back (
    original_id uuid PRIMARY KEY REFERENCES movement.movement (id),
    currency text NOT NULL,
    got bigint NOT NULL CHECK (got > 0),
    given bigint NOT NULL DEFAULT 0,
    cause_id uuid NOT NULL,
    CONSTRAINT given_back_within CHECK (given >= 0 AND given <= got)
);
SELECT kit.keep('movement.given_back', 'state');

CREATE TABLE movement.return_of (
    movement_id uuid PRIMARY KEY REFERENCES movement.incoming (movement_id),
    original_id uuid NOT NULL REFERENCES movement.given_back (original_id),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.return_of', 'history');
CREATE INDEX return_of_original ON movement.return_of (original_id);
CREATE INDEX verdict_network ON movement.verdict (lower(network_ref))
    WHERE network_ref IS NOT NULL;

-- The one completed movement that this connector sent under this reference; nothing if there is
-- none, or more than one.
CREATE FUNCTION movement.original_of(p_connector text, p_ref text,
    OUT original_id uuid, OUT source uuid, OUT currency text, OUT got bigint)
RETURNS SETOF record LANGUAGE sql STABLE SECURITY DEFINER
SET search_path = pg_catalog, pg_temp AS $$
    SELECT f.id, f.source, f.currency, f.amount
    FROM (SELECT m.id, m.source, s.currency, s.amount, count(*) OVER () AS found
        FROM movement.verdict AS v
        JOIN movement.sent AS s ON s.movement_id = v.movement_id
        JOIN movement.movement AS m ON m.id = v.movement_id
        WHERE lower(v.network_ref) = lower(p_ref) AND v.network_ref IS NOT NULL AND v.done
            AND s.connector = p_connector AND m.state = 'completed') AS f
    WHERE f.found = 1
$$;

-- Links a stored return to its original: everything is read here, nothing is taken from the
-- caller but the reference, and the money can only stand for the source of the original.
CREATE FUNCTION movement.link_return(p_id uuid, p_ref text)
RETURNS boolean LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_original uuid;
    v_currency text;
    v_got bigint;
BEGIN
    SELECT o.original_id, o.currency, o.got INTO v_original, v_currency, v_got
        FROM movement.incoming AS i
        JOIN movement.movement AS m ON m.id = i.movement_id
        CROSS JOIN LATERAL movement.original_of(i.connector, p_ref) AS o
        WHERE i.movement_id = p_id AND m.movement_type = 'return' AND m.state = 'received'
            AND i.decision IS NULL AND m.destination = o.source AND m.currency = o.currency
            -- The reference is the one the return was stored with.
            AND i.receiver_hash = sha256(convert_to(p_ref, 'UTF8'));
    IF NOT FOUND THEN
        RETURN false;
    END IF;
    INSERT INTO movement.given_back (original_id, currency, got)
        VALUES (v_original, v_currency, v_got) ON CONFLICT DO NOTHING;
    INSERT INTO movement.return_of (movement_id, original_id)
        VALUES (p_id, v_original) ON CONFLICT DO NOTHING;
    RETURN true;
END;
$$;

-- Locks the sum row of the original of this return and tells whether this amount still fits.
-- Nothing for a return without an original.
CREATE FUNCTION movement.lock_return(p_id uuid, OUT fits boolean)
RETURNS SETOF boolean LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT m.amount <= g.got - g.given
    FROM movement.return_of AS r
    JOIN movement.given_back AS g ON g.original_id = r.original_id
    JOIN movement.movement AS m ON m.id = r.movement_id
    WHERE r.movement_id = p_id
    FOR UPDATE OF g
$$;

-- What goes back to the source, or to the unclaimed account for it, counts. A return without
-- an original can never go there; above what the receiver got, the constraint refuses.
CREATE FUNCTION movement.count_return() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    v_before boolean := coalesce(OLD.decision IN ('credit', 'unclaimed'), false);
    v_after boolean := coalesce(NEW.decision IN ('credit', 'unclaimed'), false);
    v_amount bigint;
BEGIN
    SELECT m.amount INTO v_amount FROM movement.movement AS m
        WHERE m.id = NEW.movement_id AND m.movement_type = 'return';
    IF NOT FOUND OR v_before = v_after THEN
        RETURN NEW;
    END IF;
    UPDATE movement.given_back AS g
        SET given = g.given + CASE WHEN v_after THEN v_amount ELSE -v_amount END
        FROM movement.return_of AS r
        WHERE r.movement_id = NEW.movement_id AND g.original_id = r.original_id;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'a return without an original' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER count_return BEFORE UPDATE OF decision ON movement.incoming
    FOR EACH ROW EXECUTE FUNCTION movement.count_return();

REVOKE INSERT, UPDATE, DELETE ON movement.given_back, movement.return_of FROM movement_write;
REVOKE EXECUTE ON ALL FUNCTIONS IN SCHEMA movement FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.original_of(text, text), movement.link_return(uuid, text),
    movement.lock_return(uuid) TO movement_write;
