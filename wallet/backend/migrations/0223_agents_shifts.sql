-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Shifts, the cash book, the daily closing and the errands of later runs (AGT-090..095).

ALTER TABLE agents.shift
    ADD COLUMN business_date date NOT NULL DEFAULT current_date,
    ADD COLUMN currency text NOT NULL DEFAULT 'XXX' CHECK (currency ~ '^[A-Z]{3}$'),
    ADD COLUMN opening_minor bigint NOT NULL DEFAULT 0 CHECK (opening_minor >= 0),
    ADD COLUMN closing_minor bigint CHECK (closing_minor >= 0),
    ADD COLUMN expected_minor bigint,
    ADD COLUMN note_ref text,
    ADD CHECK (close_state IS DISTINCT FROM 'counted'
        OR (closing_minor IS NOT NULL AND expected_minor IS NOT NULL));
CREATE INDEX shift_by_outlet ON agents.shift (outlet_id, business_date, opened_at, shift_id);
CREATE INDEX shift_overdue ON agents.shift (opened_at) WHERE closed_at IS NULL;

-- One row for each closed day of an outlet; it never changes.
CREATE TABLE agents.day_close (
    cause_id uuid NOT NULL,
    outlet_id text NOT NULL REFERENCES agents.outlet,
    business_date date NOT NULL,
    receipt text NOT NULL,
    PRIMARY KEY (outlet_id, business_date)
);
SELECT kit.keep('agents.day_close', 'history');

CREATE OR REPLACE FUNCTION agents.guard_shift() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF EXISTS (SELECT FROM agents.day_close AS d
            WHERE d.outlet_id = NEW.outlet_id AND d.business_date = NEW.business_date) THEN
            RAISE EXCEPTION 'a closed day stays' USING ERRCODE = 'WC003';
        END IF;
    ELSIF OLD.closed_at IS NOT NULL OR NEW.outlet_id <> OLD.outlet_id
        OR NEW.party_id <> OLD.party_id OR NEW.device_id <> OLD.device_id
        OR NEW.business_date <> OLD.business_date OR NEW.currency <> OLD.currency
        OR NEW.opening_minor <> OLD.opening_minor THEN
        RAISE EXCEPTION 'a closed shift stays' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER guard_shift ON agents.shift;
CREATE TRIGGER guard_shift BEFORE INSERT OR UPDATE ON agents.shift
    FOR EACH ROW EXECUTE FUNCTION agents.guard_shift();

-- What went into (positive) or out of (negative) the drawer.
CREATE TABLE agents.cash_entry (
    cause_id uuid NOT NULL,
    entry_id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    shift_id uuid REFERENCES agents.shift,
    outlet_id text NOT NULL REFERENCES agents.outlet,
    kind text NOT NULL,
    amount_minor bigint NOT NULL,
    movement_id text CHECK (movement_id ~ '^mov_[0-9a-z]{26}$'),
    CHECK (CASE WHEN kind IN ('service_in', 'float_in', 'bank_withdrawal', 'owner_add')
            THEN amount_minor > 0
        WHEN kind IN ('service_out', 'float_out', 'bank_deposit', 'owner_take')
            THEN amount_minor < 0
        ELSE kind = 'correction' AND amount_minor <> 0 END)
);
CREATE UNIQUE INDEX entry_once ON agents.cash_entry (movement_id, kind)
    WHERE movement_id IS NOT NULL;
CREATE INDEX entry_by_shift ON agents.cash_entry (shift_id);
SELECT kit.keep('agents.cash_entry', 'history');

CREATE FUNCTION agents.guard_entry() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.shift_id IS NOT NULL THEN
        PERFORM FROM agents.shift AS s WHERE s.shift_id = NEW.shift_id
            AND s.outlet_id = NEW.outlet_id AND s.closed_at IS NULL FOR UPDATE;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'a closed shift takes no entry' USING ERRCODE = 'WC003';
        END IF;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_entry BEFORE INSERT ON agents.cash_entry
    FOR EACH ROW EXECUTE FUNCTION agents.guard_entry();

-- What a later run has to do outside; each is done once it is marked.
CREATE TABLE agents.errand (
    cause_id uuid NOT NULL,
    errand_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind text NOT NULL,
    subject text NOT NULL,
    party text NOT NULL DEFAULT '',
    due_at timestamptz NOT NULL,
    done_at timestamptz,
    UNIQUE (kind, subject, party)
);
CREATE INDEX errand_due ON agents.errand (due_at, errand_id) WHERE done_at IS NULL;
SELECT kit.keep('agents.errand', 'state');

CREATE FUNCTION agents.errand(p_kind text, p_subject text, p_party text, p_due timestamptz)
RETURNS void LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    INSERT INTO agents.errand (kind, subject, party, due_at)
    VALUES (p_kind, p_subject, p_party, p_due) ON CONFLICT DO NOTHING;
$$;

CREATE FUNCTION agents.local_date(p_now timestamptz, p_offset bigint) RETURNS date
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT ((p_now AT TIME ZONE 'UTC') + make_interval(secs => p_offset))::date;
$$;

CREATE FUNCTION agents.money(p_currency text, p_minor bigint) RETURNS jsonb
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_build_object('currencyCode', p_currency, 'minorUnits', p_minor::text);
$$;

-- The agent is always on duty; an assistant only within the hours the agent set (AGT-090).
CREATE FUNCTION agents.on_duty(p_outlet text, p_party text, p_now timestamptz, p_offset bigint)
RETURNS boolean LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT EXISTS (SELECT FROM agents.outlet AS o
            WHERE o.outlet_id = p_outlet AND o.agent_id = p_party)
        OR EXISTS (SELECT FROM agents.assistant AS a
            CROSS JOIN LATERAL jsonb_array_elements(a.working_hours) AS h
            CROSS JOIN LATERAL (SELECT (p_now AT TIME ZONE 'UTC')
                + make_interval(secs => p_offset) AS at) AS l
            WHERE a.outlet_id = p_outlet AND a.party_id = p_party AND a.active
                AND (h->>'weekday')::integer = extract(isodow FROM l.at)
                AND l.at::time >= (h->>'fromTime')::time AND l.at::time < (h->>'toTime')::time);
$$;

CREATE FUNCTION agents.shift_json(p_shift uuid) RETURNS jsonb
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'shiftId', s.shift_id, 'outletId', s.outlet_id, 'partyId', s.party_id,
        'openedAt', agents.moment(s.opened_at),
        'openingCount', jsonb_build_array(agents.money(s.currency, s.opening_minor)),
        'closedAt', agents.moment(s.closed_at),
        'closingCount', CASE WHEN s.closing_minor IS NULL THEN '[]'::jsonb
            ELSE jsonb_build_array(agents.money(s.currency, s.closing_minor)) END,
        'expected', CASE WHEN s.expected_minor IS NULL THEN '[]'::jsonb
            ELSE jsonb_build_array(agents.money(s.currency, s.expected_minor)) END,
        'difference', CASE WHEN s.expected_minor IS NULL THEN '[]'::jsonb ELSE jsonb_build_array(
            agents.money(s.currency, s.closing_minor - s.expected_minor)) END,
        'counted', s.close_state IS NOT DISTINCT FROM 'counted'))
    FROM agents.shift AS s WHERE s.shift_id = p_shift;
$$;

CREATE FUNCTION agents.open_shift(p_outlet text, p_party text, p_device text, p_minor bigint,
    p_currency text, p_now timestamptz, p_offset bigint, OUT outcome text, OUT answer text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    today date := agents.local_date(p_now, p_offset);
    made uuid;
BEGIN
    PERFORM pg_advisory_xact_lock(7324, hashtext(p_outlet));
    IF NOT agents.on_duty(p_outlet, p_party, p_now, p_offset) THEN
        outcome := 'WLT-2062';
    ELSIF EXISTS (SELECT FROM agents.day_close AS d
        WHERE d.outlet_id = p_outlet AND d.business_date = today) THEN
        outcome := 'CHANGED';
    ELSE
        INSERT INTO agents.shift (outlet_id, party_id, device_id, opened_at, business_date,
            currency, opening_minor)
        VALUES (p_outlet, p_party, p_device, p_now, today, p_currency, p_minor)
        ON CONFLICT (party_id) WHERE closed_at IS NULL DO NOTHING
        RETURNING shift_id INTO made;
        outcome := CASE WHEN made IS NULL THEN 'WLT-2063' ELSE 'OK' END;
        answer := jsonb_build_object('shift', agents.shift_json(made))::text;
    END IF;
END $$;

CREATE FUNCTION agents.close_shift(p_shift uuid, p_party text, p_minor bigint, p_currency text,
    p_note text, p_alert bigint, p_now timestamptz, OUT outcome text, OUT answer text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.shift;
    wanted bigint;
BEGIN
    SELECT s.* INTO held FROM agents.shift AS s WHERE s.shift_id = p_shift FOR UPDATE;
    IF held.shift_id IS NULL OR held.party_id <> p_party THEN
        outcome := 'NOT_FOUND';
        RETURN;
    END IF;
    SELECT held.opening_minor + coalesce(sum(e.amount_minor), 0) INTO wanted
    FROM agents.cash_entry AS e WHERE e.shift_id = p_shift;
    IF held.closed_at IS NOT NULL THEN
        outcome := 'CHANGED';
    ELSIF held.currency <> p_currency THEN
        outcome := 'CURRENCY';
    ELSIF abs(p_minor - wanted) > p_alert AND p_note IS NULL THEN
        outcome := 'NOTE';
    ELSE
        UPDATE agents.shift SET closed_at = p_now, close_state = 'counted',
            closing_minor = p_minor, expected_minor = wanted, note_ref = p_note
        WHERE shift_id = p_shift;
        IF abs(p_minor - wanted) > p_alert THEN
            PERFORM agents.errand('difference', p_shift::text, o.agent_id, p_now)
            FROM agents.outlet AS o WHERE o.outlet_id = held.outlet_id;
        END IF;
        outcome := 'OK';
        answer := jsonb_build_object('shift', agents.shift_json(p_shift))::text;
    END IF;
END $$;

CREATE FUNCTION agents.record_entry(p_shift uuid, p_party text, p_kind text, p_minor bigint,
    p_currency text, p_movement text, p_now timestamptz, p_offset bigint,
    OUT outcome text, OUT answer text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    held agents.shift;
    made uuid;
BEGIN
    SELECT s.* INTO held FROM agents.shift AS s WHERE s.shift_id = p_shift FOR UPDATE;
    IF held.shift_id IS NULL OR held.party_id <> p_party THEN
        outcome := 'NOT_FOUND';
    ELSIF held.closed_at IS NOT NULL THEN
        outcome := 'WLT-2063';
    ELSIF NOT agents.on_duty(held.outlet_id, p_party, p_now, p_offset) THEN
        outcome := 'WLT-2062';
    ELSIF held.currency <> p_currency THEN
        outcome := 'CURRENCY';
    ELSE
        INSERT INTO agents.cash_entry (shift_id, outlet_id, kind, amount_minor, movement_id)
        VALUES (p_shift, held.outlet_id, p_kind, p_minor, p_movement)
        ON CONFLICT (movement_id, kind) WHERE movement_id IS NOT NULL DO NOTHING
        RETURNING entry_id INTO made;
        outcome := CASE WHEN made IS NULL THEN 'CHANGED' ELSE 'OK' END;
        answer := jsonb_build_object('entryId', made)::text;
    END IF;
END $$;

CREATE FUNCTION agents.day_receipt(p_outlet text, p_date date) RETURNS jsonb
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
        'commission', '[]'::jsonb,
        'differences', (SELECT coalesce(jsonb_agg(agents.money(d.currency, d.total)
                ORDER BY d.currency), '[]')
            FROM (SELECT s.currency, sum(s.closing_minor - s.expected_minor)::bigint AS total
                FROM agents.shift AS s
                WHERE s.outlet_id = p_outlet AND s.business_date = p_date
                    AND s.close_state = 'counted'
                GROUP BY s.currency) AS d));
$$;

CREATE FUNCTION agents.close_day(p_outlet text, p_date date, p_now timestamptz, p_offset bigint,
    OUT outcome text, OUT answer text)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7324, hashtext(p_outlet));
    SELECT d.receipt INTO answer FROM agents.day_close AS d
    WHERE d.outlet_id = p_outlet AND d.business_date = p_date;
    IF answer IS NOT NULL THEN
        outcome := 'OK';
    ELSIF p_date > agents.local_date(p_now, p_offset) OR EXISTS (SELECT FROM agents.shift AS s
        WHERE s.outlet_id = p_outlet AND s.business_date = p_date AND s.closed_at IS NULL) THEN
        outcome := 'CHANGED';
    ELSE
        answer := agents.day_receipt(p_outlet, p_date)::text;
        INSERT INTO agents.day_close (outlet_id, business_date, receipt)
        VALUES (p_outlet, p_date, answer);
        outcome := 'OK';
    END IF;
END $$;

CREATE FUNCTION agents.cash_book(p_outlet text, p_party text, p_from date, p_to date,
    p_after uuid) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH page AS (
        SELECT s.shift_id, s.opened_at, row_number() OVER (ORDER BY s.opened_at, s.shift_id) AS n
        FROM agents.shift AS s
        WHERE s.outlet_id = p_outlet AND (p_party IS NULL OR s.party_id = p_party)
            AND (p_from IS NULL OR s.business_date >= p_from)
            AND (p_to IS NULL OR s.business_date <= p_to)
            AND (p_after IS NULL OR (s.opened_at, s.shift_id) >
                (SELECT a.opened_at, a.shift_id FROM agents.shift AS a WHERE a.shift_id = p_after))
        ORDER BY s.opened_at, s.shift_id LIMIT 51)
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'shifts', coalesce(jsonb_agg(agents.shift_json(p.shift_id) ORDER BY p.n)
            FILTER (WHERE p.n <= 50), '[]'),
        'nextPageToken', CASE WHEN count(*) > 50 THEN
            (SELECT l.shift_id::text FROM page AS l WHERE l.n = 50) END))::text
    FROM page AS p;
$$;

-- A shift left open too long ends without a count (AGT-092).
CREATE FUNCTION agents.close_overdue(p_before timestamptz, p_now timestamptz, p_page bigint)
RETURNS bigint LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (SELECT s.shift_id FROM agents.shift AS s
        WHERE s.closed_at IS NULL AND s.opened_at < p_before
        ORDER BY s.opened_at LIMIT p_page FOR UPDATE SKIP LOCKED),
    ended AS (UPDATE agents.shift AS s SET closed_at = p_now, close_state = 'unconfirmed'
        FROM due WHERE s.shift_id = due.shift_id RETURNING s.shift_id, s.outlet_id),
    told AS (SELECT agents.errand('not_counted', e.shift_id::text, o.agent_id, p_now)
        FROM ended AS e JOIN agents.outlet AS o ON o.outlet_id = e.outlet_id)
    SELECT count(*) FROM told;
$$;

GRANT EXECUTE ON FUNCTION agents.errand(text, text, text, timestamptz),
    agents.local_date(timestamptz, bigint), agents.money(text, bigint),
    agents.on_duty(text, text, timestamptz, bigint), agents.shift_json(uuid),
    agents.open_shift(text, text, text, bigint, text, timestamptz, bigint),
    agents.close_shift(uuid, text, bigint, text, text, bigint, timestamptz),
    agents.record_entry(uuid, text, text, bigint, text, text, timestamptz, bigint),
    agents.day_receipt(text, date), agents.close_day(text, date, timestamptz, bigint),
    agents.cash_book(text, text, date, date, uuid),
    agents.close_overdue(timestamptz, timestamptz, bigint)
    TO agents_write;
GRANT EXECUTE ON FUNCTION agents.local_date(timestamptz, bigint), agents.money(text, bigint),
    agents.on_duty(text, text, timestamptz, bigint), agents.shift_json(uuid),
    agents.cash_book(text, text, date, date, uuid)
    TO agents_read;
