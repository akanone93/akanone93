-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Commission: one item for each movement and receiver, one payout for each period
-- (AGT-072, AGT-073, AGT-075).

CREATE TABLE agents.commission_payout (
    cause_id uuid NOT NULL,
    payout_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    agent_id text NOT NULL,
    period text NOT NULL,
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    amount_minor bigint NOT NULL CHECK (amount_minor > 0),
    movement_id text UNIQUE CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    UNIQUE (agent_id, period, currency)
);
CREATE INDEX payout_unpaid ON agents.commission_payout (payout_id) WHERE movement_id IS NULL;
SELECT kit.keep('agents.commission_payout', 'state');

CREATE TABLE agents.commission (
    cause_id uuid NOT NULL,
    item_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    movement_id text NOT NULL,
    receiver_id text NOT NULL,
    clawback boolean NOT NULL DEFAULT false,
    outlet_id text NOT NULL REFERENCES agents.outlet,
    currency text NOT NULL,
    gross_minor bigint NOT NULL,
    tax_minor bigint NOT NULL,
    net_minor bigint NOT NULL,
    earned_on date NOT NULL,
    state text NOT NULL DEFAULT 'accrued' CHECK (state IN ('accrued', 'paid', 'clawed_back')),
    payout_id uuid REFERENCES agents.commission_payout,
    UNIQUE (movement_id, receiver_id, clawback),
    CHECK (net_minor = gross_minor - tax_minor),
    CHECK (CASE WHEN clawback THEN gross_minor < 0 ELSE gross_minor > 0 END)
);
CREATE INDEX commission_by_receiver ON agents.commission (receiver_id, item_id);
CREATE INDEX commission_open ON agents.commission (receiver_id, earned_on)
    WHERE payout_id IS NULL AND state = 'accrued';
CREATE INDEX commission_by_payout ON agents.commission (payout_id);
CREATE INDEX commission_by_day ON agents.commission (outlet_id, earned_on);
SELECT kit.keep('agents.commission', 'state');

CREATE FUNCTION agents.guard_commission() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.movement_id <> OLD.movement_id OR NEW.receiver_id <> OLD.receiver_id
        OR NEW.gross_minor <> OLD.gross_minor OR NEW.tax_minor <> OLD.tax_minor
        OR (OLD.payout_id IS NOT NULL AND NEW.payout_id IS DISTINCT FROM OLD.payout_id)
        OR (OLD.state = 'clawed_back' AND NEW.state <> OLD.state)
        OR (OLD.state = 'paid' AND NEW.state = 'accrued') THEN
        RAISE EXCEPTION 'an item is paid once and keeps its figures' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_commission BEFORE UPDATE ON agents.commission
    FOR EACH ROW EXECUTE FUNCTION agents.guard_commission();

-- A completed service earns once; a deal with an own wallet earns nothing (AGT-056).
CREATE FUNCTION agents.accrue() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    INSERT INTO agents.commission (movement_id, receiver_id, outlet_id, currency, gross_minor,
        tax_minor, net_minor, earned_on)
    VALUES (NEW.movement_id, NEW.agent_id, NEW.outlet_id, NEW.currency, NEW.commission_minor,
        NEW.commission_tax_minor, NEW.commission_minor - NEW.commission_tax_minor,
        NEW.business_date)
    ON CONFLICT (movement_id, receiver_id, clawback) DO NOTHING;
    RETURN NEW;
END $$;
CREATE TRIGGER accrue AFTER UPDATE ON agents.cash_service
    FOR EACH ROW WHEN (OLD.state = 'prepared' AND NEW.state = 'completed'
        AND NEW.commission_minor > 0 AND NOT NEW.own_deal)
    EXECUTE FUNCTION agents.accrue();

CREATE FUNCTION agents.claw_back(p_movement text, p_today date) RETURNS bigint
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    item agents.commission;
    done bigint := 0;
BEGIN
    FOR item IN SELECT c.* FROM agents.commission AS c
        WHERE c.movement_id = p_movement AND NOT c.clawback AND c.state <> 'clawed_back'
        FOR UPDATE LOOP
        UPDATE agents.commission SET state = 'clawed_back' WHERE item_id = item.item_id;
        IF item.payout_id IS NOT NULL THEN
            INSERT INTO agents.commission (movement_id, receiver_id, clawback, outlet_id,
                currency, gross_minor, tax_minor, net_minor, earned_on)
            VALUES (item.movement_id, item.receiver_id, true, item.outlet_id, item.currency,
                -item.gross_minor, -item.tax_minor, -item.net_minor, p_today)
            ON CONFLICT (movement_id, receiver_id, clawback) DO NOTHING;
        END IF;
        done := done + 1;
    END LOOP;
    RETURN done;
END $$;

-- Puts what is due into one payout for each agent and period. An agent is paid each item
-- after its payment (`instant`), or what was earned before today or before this month.
CREATE FUNCTION agents.make_payouts(p_today date, p_page bigint) RETURNS bigint
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    due record;
    made uuid;
    done bigint := 0;
BEGIN
    PERFORM pg_advisory_xact_lock(7326, 0);
    FOR due IN
        SELECT c.receiver_id, c.currency,
            CASE a.payout_rhythm WHEN 'instant' THEN min(c.item_id::text)
                WHEN 'daily' THEN (p_today - 1)::text
                ELSE to_char(p_today - interval '1 month', 'YYYY-MM') END AS period,
            sum(c.net_minor)::bigint AS total, array_agg(c.item_id) AS items
        FROM agents.commission AS c
        JOIN agents.agent AS a ON a.party_id = c.receiver_id AND a.state <> 'terminated'
        WHERE c.payout_id IS NULL AND c.state = 'accrued'
            AND (a.payout_rhythm = 'instant'
                OR a.payout_rhythm = 'daily' AND c.earned_on < p_today
                OR a.payout_rhythm = 'monthly' AND c.earned_on < date_trunc('month', p_today))
        GROUP BY c.receiver_id, c.currency, a.payout_rhythm,
            CASE WHEN a.payout_rhythm = 'instant' THEN c.item_id END
        HAVING sum(c.net_minor) > 0
        ORDER BY c.receiver_id LIMIT p_page
    LOOP
        made := NULL;
        INSERT INTO agents.commission_payout (agent_id, period, currency, amount_minor)
        VALUES (due.receiver_id, due.period, due.currency, due.total)
        ON CONFLICT (agent_id, period, currency) DO NOTHING RETURNING payout_id INTO made;
        IF made IS NOT NULL THEN
            UPDATE agents.commission SET payout_id = made WHERE item_id = ANY (due.items);
            done := done + 1;
        END IF;
    END LOOP;
    RETURN done;
END $$;

-- Marks a payout as paid, once.
CREATE FUNCTION agents.paid_out(p_payout uuid, p_movement text, OUT agent text,
    OUT period text, OUT currency text, OUT amount bigint)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    UPDATE agents.commission_payout AS p SET movement_id = p_movement
    WHERE p.payout_id = p_payout AND p.movement_id IS NULL
    RETURNING p.agent_id, p.period, p.currency, p.amount_minor
    INTO agent, period, currency, amount;
    UPDATE agents.commission AS c SET state = 'paid'
    WHERE c.payout_id = p_payout AND c.state = 'accrued' AND agent IS NOT NULL;
END $$;

CREATE FUNCTION agents.item_json(c agents.commission) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('itemId', c.item_id, 'outletId', c.outlet_id,
        'gross', agents.money(c.currency, c.gross_minor),
        'tax', agents.money(c.currency, c.tax_minor),
        'net', agents.money(c.currency, c.net_minor), 'state', c.state,
        'payoutMovementId', (SELECT p.movement_id FROM agents.commission_payout AS p
            WHERE p.payout_id = c.payout_id)));
$$;

CREATE FUNCTION agents.commission_page(p_agent text, p_after uuid) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH page AS (SELECT c AS item, c.item_id, row_number() OVER (ORDER BY c.item_id) AS n
        FROM agents.commission AS c
        WHERE c.receiver_id = p_agent AND (p_after IS NULL OR c.item_id > p_after)
        ORDER BY c.item_id LIMIT 51)
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'items', coalesce(jsonb_agg(agents.item_json(p.item) ORDER BY p.n)
            FILTER (WHERE p.n <= 50), '[]'),
        'nextPageToken', CASE WHEN count(*) > 50 THEN
            (SELECT l.item_id::text FROM page AS l WHERE l.n = 50) END))::text
    FROM page AS p;
$$;

-- The lines of one month; `lastmonth` is the month before today.
CREATE FUNCTION agents.statement_lines(p_agent text, p_period text, p_today date) RETURNS text
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    first date;
BEGIN
    IF p_period = 'lastmonth' THEN
        first := date_trunc('month', p_today - interval '1 month');
    ELSIF p_period ~ '^[0-9]{4}-(0[1-9]|1[0-2])$' THEN
        first := (p_period || '-01')::date;
    ELSE
        RETURN NULL;
    END IF;
    RETURN (SELECT coalesce(jsonb_agg(agents.item_json(c) ORDER BY c.item_id), '[]')::text
        FROM agents.commission AS c WHERE c.receiver_id = p_agent
            AND c.earned_on >= first AND c.earned_on < first + interval '1 month');
END $$;

CREATE OR REPLACE FUNCTION agents.day_receipt(p_outlet text, p_date date) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('outletId', p_outlet, 'businessDate', p_date::text,
        'totals', (SELECT coalesce(jsonb_agg(jsonb_build_object(
                'kind', 'AGENT_CASH_ENTRY_KIND_' || upper(t.kind), 'entries', t.entries,
                'amount', agents.money(t.currency, t.total)) ORDER BY t.kind, t.currency), '[]')
            FROM (SELECT e.kind, s.currency, count(*) AS entries,
                    abs(sum(e.amount_minor))::bigint AS total
                FROM agents.shift AS s JOIN agents.cash_entry AS e ON e.shift_id = s.shift_id
                WHERE s.outlet_id = p_outlet AND s.business_date = p_date
                GROUP BY e.kind, s.currency) AS t),
        'commission', (SELECT coalesce(jsonb_agg(agents.money(k.currency, k.total)
                ORDER BY k.currency), '[]')
            FROM (SELECT c.currency, sum(c.net_minor)::bigint AS total
                FROM agents.commission AS c
                WHERE c.outlet_id = p_outlet AND c.earned_on = p_date
                GROUP BY c.currency) AS k),
        'differences', (SELECT coalesce(jsonb_agg(agents.money(d.currency, d.total)
                ORDER BY d.currency), '[]')
            FROM (SELECT s.currency, sum(s.closing_minor - s.expected_minor)::bigint AS total
                FROM agents.shift AS s
                WHERE s.outlet_id = p_outlet AND s.business_date = p_date
                    AND s.close_state = 'counted'
                GROUP BY s.currency) AS d));
$$;

GRANT EXECUTE ON FUNCTION agents.claw_back(text, date), agents.make_payouts(date, bigint),
    agents.paid_out(uuid, text), agents.item_json(agents.commission),
    agents.commission_page(text, uuid), agents.statement_lines(text, text, date)
    TO agents_write;
GRANT EXECUTE ON FUNCTION agents.item_json(agents.commission),
    agents.commission_page(text, uuid), agents.statement_lines(text, text, date)
    TO agents_read;
