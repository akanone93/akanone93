-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- Payments that an adult makes for another adult (PTY-123, PTY-125, PTY-127). The quote names
-- the relation under which it was made; the movement keeps it with the acting person, and the
-- sum of a calendar month is counted here under a lock of the relation.

CREATE TABLE movement.quote_helper (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    relation_id uuid NOT NULL,
    person text NOT NULL CHECK (person ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.quote_helper', 'history');

CREATE TABLE movement.helped (
    movement_id uuid PRIMARY KEY REFERENCES movement.movement (id),
    relation_id uuid NOT NULL,
    person text NOT NULL CHECK (person ~ '^pty_[0-9a-hjkmnp-tv-z]{26}$'),
    month text NOT NULL CHECK (month ~ '^[0-9]{4}-[0-9]{2}$'),
    units bigint NOT NULL CHECK (units > 0),
    cause_id uuid NOT NULL
);
CREATE INDEX helped_by_month ON movement.helped (relation_id, month);
SELECT kit.keep('movement.helped', 'history');

-- What the payments of this relation have taken in this month. Money that did not move gives
-- its part back by the state of its movement, so exactly once; a return gives nothing back.
CREATE FUNCTION movement.helped_sum(p_relation uuid, p_month text) RETURNS numeric
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    SELECT coalesce(sum(h.units), 0) FROM movement.helped AS h
        JOIN movement.movement AS m ON m.id = h.movement_id
        WHERE h.relation_id = p_relation AND h.month = p_month
            AND m.state NOT IN ('refused', 'failed', 'cancelled', 'expired');
$$;

CREATE FUNCTION movement.put_quote_helper(p_quote uuid, p_relation uuid, p_person text)
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.quote_helper (quote_id, relation_id, person)
        VALUES (p_quote, p_relation, p_person);
$$;

-- Takes the total of this new movement from the month; false if the sum would be passed, the
-- currency is another one, or the quote was made under another relation or by somebody else.
CREATE FUNCTION movement.take_help(p_movement uuid, p_relation uuid, p_person text, p_month text,
    p_currency text, p_most bigint) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    m movement.movement%ROWTYPE;
BEGIN
    PERFORM pg_advisory_xact_lock(hashtextextended('movement.help:' || p_relation::text, 0));
    SELECT * INTO m FROM movement.movement AS x WHERE x.id = p_movement;
    IF NOT FOUND OR m.currency <> p_currency OR m.party = p_person
        OR NOT EXISTS (SELECT FROM movement.quote_helper AS q WHERE q.quote_id = m.quote_id
            AND q.relation_id = p_relation AND q.person = p_person)
        OR movement.helped_sum(p_relation, p_month) + m.total > p_most
    THEN
        RETURN false;
    END IF;
    INSERT INTO movement.helped (movement_id, relation_id, person, month, units)
        VALUES (p_movement, p_relation, p_person, p_month, m.total);
    RETURN true;
END;
$$;

-- A movement of such a quote never stands without its entry: whoever forgets to count it
-- changes nothing.
CREATE FUNCTION movement.check_helped() RETURNS trigger
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT FROM movement.quote_helper AS q WHERE q.quote_id = NEW.quote_id)
        AND NOT EXISTS (SELECT FROM movement.helped AS h WHERE h.movement_id = NEW.id)
    THEN
        RAISE EXCEPTION 'a payment for another person is not counted'
            USING ERRCODE = 'check_violation', CONSTRAINT = 'movement_helped';
    END IF;
    RETURN NULL;
END;
$$;
CREATE CONSTRAINT TRIGGER movement_helped AFTER INSERT ON movement.movement
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.quote_id IS NOT NULL)
    EXECUTE FUNCTION movement.check_helped();
ALTER TABLE movement.movement ENABLE ALWAYS TRIGGER movement_helped;

REVOKE INSERT, UPDATE, DELETE ON movement.quote_helper, movement.helped FROM movement_write;
REVOKE EXECUTE ON FUNCTION movement.helped_sum(uuid, text),
    movement.put_quote_helper(uuid, uuid, text),
    movement.take_help(uuid, uuid, text, text, text, bigint), movement.check_helped() FROM PUBLIC;
GRANT EXECUTE ON FUNCTION movement.put_quote_helper(uuid, uuid, text),
    movement.take_help(uuid, uuid, text, text, text, bigint) TO movement_write;
GRANT EXECUTE ON FUNCTION movement.helped_sum(uuid, text) TO movement_read, movement_write;
