-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The mandate of a program that pays for a person (PMT-100 to PMT-106): its key, the sum of a
-- period, the amount above which the person decides, and the shops. It pays merchants of this
-- list and nothing else. Every payment needs a statement that the program has signed, and one
-- order of the program moves money once.

CREATE TABLE movement.mandate_program (
    mandate_id uuid PRIMARY KEY REFERENCES movement.mandate (id),
    public_key bytea NOT NULL CHECK (octet_length(public_key) = 65),
    period text NOT NULL CHECK (period IN ('daily', 'weekly', 'monthly')),
    period_most bigint NOT NULL CHECK (period_most > 0),
    ask_above bigint CHECK (ask_above > 0),
    shops uuid[] NOT NULL CHECK (cardinality(shops) BETWEEN 1 AND 20),
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.mandate_program', 'history');

-- The order of the program for which a quote was made.
CREATE TABLE movement.program_order (
    quote_id uuid PRIMARY KEY REFERENCES movement.quote (id),
    mandate_id uuid NOT NULL REFERENCES movement.mandate_program (mandate_id),
    order_id uuid NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('movement.program_order', 'history');
CREATE INDEX program_order_used ON movement.program_order (mandate_id, order_id);

CREATE FUNCTION movement.put_program(p_mandate uuid, p_key bytea, p_period text, p_most bigint,
    p_ask bigint, p_shops uuid[]) RETURNS boolean
LANGUAGE plpgsql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d movement.mandate%ROWTYPE;
BEGIN
    SELECT * INTO d FROM movement.mandate WHERE id = p_mandate FOR UPDATE;
    -- The same again changes nothing, whatever became of the mandate.
    IF EXISTS (SELECT FROM movement.mandate_program AS p WHERE p.mandate_id = p_mandate
        AND (p.public_key, p.period, p.period_most, p.ask_above, p.shops)
            IS NOT DISTINCT FROM (p_key, p_period, p_most, p_ask, p_shops))
    THEN
        RETURN true;
    END IF;
    IF d.id IS NULL OR d.owner <> 'payments' OR d.rhythm <> 'any' OR d.last_day IS NULL
        OR d.executions IS NOT NULL OR d.destination <> d.id OR d.most > p_most
        OR p_ask > d.most OR d.state <> 'waiting'
    THEN
        RETURN false;
    END IF;
    INSERT INTO movement.mandate_program
        (mandate_id, public_key, period, period_most, ask_above, shops)
        VALUES (p_mandate, p_key, p_period, p_most, p_ask, p_shops)
        ON CONFLICT (mandate_id) DO NOTHING;
    RETURN FOUND;
END;
$$;

CREATE FUNCTION movement.put_program_order(p_quote uuid, p_mandate uuid, p_order uuid)
RETURNS void LANGUAGE sql SECURITY DEFINER SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO movement.program_order (quote_id, mandate_id, order_id)
        VALUES (p_quote, p_mandate, p_order);
$$;

-- Whether the program of this mandate may make this payment at this time. To be asked under
-- the lock of the mandate. A period runs backwards from the payment; a payment without success
-- gives its part back, a refund does not.
CREATE FUNCTION movement.program_allows(p_mandate uuid, p_movement uuid, p_now bigint)
RETURNS boolean LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT m.movement_type = 'merchant_payment' AND s.merchant_id = ANY (p.shops)
        AND m.amount <= coalesce(p.ask_above, m.amount)
        AND m.total + coalesce((SELECT sum(x.total) FROM movement.mandate_use AS u
            JOIN movement.movement AS x ON x.id = u.movement_id
            WHERE u.mandate_id = p_mandate
                AND x.state NOT IN ('refused', 'failed', 'cancelled', 'expired')
                AND u.used_ms > p_now - CASE p.period WHEN 'daily' THEN 86400000
                    WHEN 'weekly' THEN 604800000 ELSE 2678400000 END), 0) <= p.period_most
        AND NOT EXISTS (SELECT FROM movement.program_order AS other
            JOIN movement.movement AS x ON x.quote_id = other.quote_id
            JOIN movement.mandate_use AS u ON u.movement_id = x.id
            WHERE other.mandate_id = p_mandate AND other.order_id = o.order_id)
    FROM movement.movement AS m
        JOIN movement.mandate_program AS p ON p.mandate_id = p_mandate
        JOIN movement.shop_quote AS s ON s.quote_id = m.quote_id
        JOIN movement.program_order AS o ON o.quote_id = m.quote_id AND o.mandate_id = p_mandate
    WHERE m.id = p_movement
$$;

-- As in 0074, with the program in place of the one receiver.
CREATE OR REPLACE FUNCTION movement.guard_use() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    d movement.mandate%ROWTYPE;
    m movement.movement%ROWTYPE;
    period bigint;
    of_program boolean;
BEGIN
    SELECT * INTO d FROM movement.mandate WHERE id = NEW.mandate_id FOR UPDATE;
    SELECT * INTO m FROM movement.movement WHERE id = NEW.movement_id;
    of_program := EXISTS (SELECT FROM movement.mandate_program AS p WHERE p.mandate_id = d.id);
    period := CASE d.rhythm WHEN 'daily' THEN 86400000 WHEN 'weekly' THEN 604800000
        WHEN 'biweekly' THEN 1209600000 WHEN 'monthly' THEN 2419200000
        WHEN 'yearly' THEN 31536000000 END;
    IF d.state IS DISTINCT FROM 'active' OR NEW.amount > d.most
        OR (NEW.amount, m.currency, m.party) IS DISTINCT FROM (m.amount, d.currency, d.party)
        OR (of_program AND movement.program_allows(d.id, m.id, NEW.used_ms) IS NOT TRUE)
        OR (NOT of_program AND m.destination IS DISTINCT FROM d.destination)
        OR NEW.execution > d.executions
        OR (to_timestamp(NEW.used_ms / 1000) AT TIME ZONE 'UTC')::date > d.last_day
        OR NOT EXISTS (SELECT FROM movement.quote_mandate AS l WHERE l.quote_id = m.quote_id
            AND l.mandate_id = d.id AND l.execution = NEW.execution)
        OR EXISTS (SELECT FROM movement.mandate_use AS u WHERE u.mandate_id = d.id
            AND (d.rhythm = 'once' OR u.used_ms > NEW.used_ms - period))
    THEN
        RAISE EXCEPTION 'the mandate does not allow it' USING ERRCODE = 'check_violation';
    END IF;
    UPDATE movement.mandate SET last_execution = greatest(last_execution, NEW.execution),
        etag = etag + 1 WHERE id = d.id;
    RETURN NEW;
END;
$$;

REVOKE INSERT, UPDATE, DELETE ON movement.mandate_program, movement.program_order
    FROM movement_write;
REVOKE EXECUTE ON FUNCTION
    movement.put_program(uuid, bytea, text, bigint, bigint, uuid[]),
    movement.put_program_order(uuid, uuid, uuid),
    movement.program_allows(uuid, uuid, bigint) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION
    movement.put_program(uuid, bytea, text, bigint, bigint, uuid[]),
    movement.put_program_order(uuid, uuid, uuid) TO movement_write;
