-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The finder, the genuine check and reports of closed outlets (AGT-100..103), and the receipts
-- of services (AGT-105).

ALTER TABLE agents.outlet
    ADD COLUMN lat_e7 bigint GENERATED ALWAYS AS
        (((location ->> 'latitude')::numeric * 10000000)::bigint) STORED,
    ADD COLUMN lon_e7 bigint GENERATED ALWAYS AS
        (((location ->> 'longitude')::numeric * 10000000)::bigint) STORED,
    -- What the expected cash of the open shifts allows, renewed at most every 15 minutes so
    -- that asking again and again does not follow the cash of an outlet.
    ADD COLUMN cash_level text NOT NULL DEFAULT 'no'
        CHECK (cash_level IN ('yes', 'limited', 'no')),
    ADD COLUMN cash_level_at timestamptz;
CREATE INDEX outlet_found ON agents.outlet (lat_e7) WHERE state = 'open';
CREATE INDEX outlet_level_due ON agents.outlet (cash_level_at NULLS FIRST) WHERE state = 'open';
CREATE INDEX shift_open_by_outlet ON agents.shift (outlet_id) WHERE closed_at IS NULL;
CREATE INDEX cash_entry_of_shift ON agents.cash_entry (shift_id);

CREATE TABLE agents.closed_report (
    cause_id uuid NOT NULL,
    report_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    outlet_id text NOT NULL REFERENCES agents.outlet,
    party_id text NOT NULL CHECK (party_id ~ '^(pty|dev)_[0-9a-z]{26}$'),
    reason_code text NOT NULL,
    at timestamptz NOT NULL
);
CREATE INDEX report_by_party ON agents.closed_report (party_id, at);
CREATE INDEX report_by_outlet ON agents.closed_report (outlet_id, at);
CREATE INDEX report_by_time ON agents.closed_report (at);
SELECT kit.keep('agents.closed_report', 'history');

-- One report of a person for an outlet a day, and three in all. The rule stands here, so that
-- no writer counts one person twice.
CREATE FUNCTION agents.guard_report() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    PERFORM pg_advisory_xact_lock(7328, hashtext(NEW.party_id));
    IF EXISTS (SELECT FROM agents.closed_report AS r WHERE r.party_id = NEW.party_id
            AND r.outlet_id = NEW.outlet_id AND r.at > NEW.at - interval '24 hours')
        OR (SELECT count(*) FROM agents.closed_report AS r WHERE r.party_id = NEW.party_id
            AND r.at > NEW.at - interval '24 hours') >= 3 THEN
        RETURN NULL;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_report BEFORE INSERT ON agents.closed_report
    FOR EACH ROW EXECUTE FUNCTION agents.guard_report();

CREATE FUNCTION agents.report_closed(p_number text, p_party text, p_reason text,
    p_now timestamptz) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    named text;
BEGIN
    SELECT o.outlet_id INTO named FROM agents.outlet AS o
    WHERE o.number = p_number AND o.state NOT IN ('setup', 'closed');
    IF named IS NULL THEN
        RETURN 'WLT-2064';
    END IF;
    INSERT INTO agents.closed_report (outlet_id, party_id, reason_code, at)
    VALUES (named, p_party, p_reason, p_now);
    RETURN CASE WHEN FOUND THEN 'COUNTED' ELSE 'NOT_COUNTED' END;
END $$;

-- An item for `agent_review` for each outlet that enough persons reported, once a day.
CREATE FUNCTION agents.reports_due(p_now timestamptz, p_needed bigint) RETURNS bigint
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (SELECT r.outlet_id FROM agents.closed_report AS r
        WHERE r.at > p_now - interval '24 hours'
        GROUP BY r.outlet_id HAVING count(DISTINCT r.party_id) >= p_needed)
    SELECT count(agents.errand('closed_report', format('outlet %s reported closed on %s',
        d.outlet_id, (p_now AT TIME ZONE 'UTC')::date), '', p_now)) FROM due AS d;
$$;

CREATE FUNCTION agents.refresh_levels(p_now timestamptz, p_low bigint, p_high bigint,
    p_page bigint) RETURNS bigint
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH due AS (SELECT o.outlet_id FROM agents.outlet AS o
        WHERE o.state = 'open'
            AND (o.cash_level_at IS NULL OR o.cash_level_at <= p_now - interval '15 minutes')
        ORDER BY o.cash_level_at NULLS FIRST LIMIT p_page FOR UPDATE SKIP LOCKED),
    cash AS (SELECT d.outlet_id, (SELECT sum(s.opening_minor + coalesce((
                SELECT sum(e.amount_minor) FROM agents.cash_entry AS e
                WHERE e.shift_id = s.shift_id), 0))
            FROM agents.shift AS s
            WHERE s.outlet_id = d.outlet_id AND s.closed_at IS NULL) AS expected
        FROM due AS d),
    set AS (UPDATE agents.outlet AS o SET cash_level_at = p_now, cash_level = CASE
            WHEN c.expected IS NULL OR c.expected < p_low THEN 'no'
            WHEN c.expected < p_high THEN 'limited' ELSE 'yes' END
        FROM cash AS c WHERE o.outlet_id = c.outlet_id RETURNING 1)
    SELECT count(*) FROM set;
$$;

-- What the public sees of an outlet: no amount and no ID. The class of cash is the worse of the
-- agent's own switch and the level; an outlet that enough persons reported is shown as closed
-- for the time being.
CREATE FUNCTION agents.public_outlet(o agents.outlet, p_since timestamptz, p_needed bigint)
RETURNS jsonb LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH marked AS (SELECT count(DISTINCT r.party_id) >= p_needed AS yes
        FROM agents.closed_report AS r
        WHERE r.outlet_id = o.outlet_id AND r.at > p_since)
    SELECT jsonb_build_object('number', o.number, 'publicName', o.public_name,
        'addressText', o.address_text, 'location', o.location,
        'state', 'AGENT_OUTLET_STATE_' || upper(
            CASE WHEN m.yes AND o.state = 'open' THEN 'closed_temporarily' ELSE o.state END),
        'services', (SELECT coalesce(jsonb_agg('AGENT_SERVICE_KIND_' || upper(s)), '[]')
            FROM unnest(o.services) AS s),
        'hours', o.hours, 'accessible', o.accessible, 'languages', to_jsonb(o.languages),
        'cashClass', 'AGENT_CASH_CLASS_' || upper(CASE
            WHEN m.yes OR 'no' IN (o.cash_class, o.cash_level) THEN 'no'
            WHEN 'limited' IN (o.cash_class, o.cash_level) THEN 'limited' ELSE 'yes' END))
    FROM marked AS m;
$$;

-- The nearest open outlets within one degree of latitude. The place of the searcher is only a
-- parameter: it is written nowhere.
CREATE FUNCTION agents.find_outlets(p_lat bigint, p_lon bigint, p_cosine bigint,
    p_service text, p_max bigint, p_since timestamptz, p_needed bigint) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH near AS (SELECT o AS outlet, o.outlet_id,
            power((o.lat_e7 - p_lat)::numeric, 2) + power(least(abs(o.lon_e7 - p_lon),
                3600000000 - abs(o.lon_e7 - p_lon))::numeric * p_cosine / 1000000, 2) AS far
        FROM agents.outlet AS o
        WHERE o.state = 'open' AND o.lat_e7 BETWEEN p_lat - 10000000 AND p_lat + 10000000
            AND (p_service IS NULL OR p_service = ANY (o.services))
        ORDER BY far, o.outlet_id LIMIT p_max)
    SELECT jsonb_build_object('outlets', coalesce(jsonb_agg(
        agents.public_outlet(n.outlet, p_since, p_needed) ORDER BY n.far, n.outlet_id), '[]'))::text
    FROM near AS n;
$$;

-- Whether a number or a sticker is a registered outlet (AGT-102).
CREATE FUNCTION agents.check_outlet(p_number text, p_code text, p_since timestamptz,
    p_needed bigint, OUT outcome text, OUT answer text)
LANGUAGE plpgsql STABLE SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    code agents.outlet_code;
    held agents.outlet;
BEGIN
    outcome := 'WLT-2064';
    IF p_code IS NOT NULL THEN
        SELECT c.* INTO code FROM agents.outlet_code AS c WHERE c.code_id = p_code;
        IF code.code_id IS NULL THEN
            RETURN;
        ELSIF code.voided_at IS NOT NULL THEN
            outcome := 'WLT-2065';
            RETURN;
        END IF;
        SELECT o.* INTO held FROM agents.outlet AS o WHERE o.outlet_id = code.outlet_id;
        IF p_number IS NOT NULL AND held.number <> p_number THEN
            RETURN;
        END IF;
    ELSE
        SELECT o.* INTO held FROM agents.outlet AS o WHERE o.number = p_number;
    END IF;
    IF held.outlet_id IS NULL OR held.state IN ('setup', 'closed') THEN
        RETURN;
    END IF;
    outcome := 'OK';
    answer := jsonb_build_object('outlet',
        agents.public_outlet(held, p_since, p_needed))::text;
END $$;

CREATE FUNCTION agents.tell_ended() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NEW.state = 'failed' THEN
        PERFORM agents.errand('failed', NEW.quote_id, NEW.customer_id, NEW.created_at);
        IF NEW.actor_id IS NOT NULL THEN
            PERFORM agents.errand('failed', NEW.quote_id, NEW.actor_id, NEW.created_at);
        END IF;
    ELSIF NEW.kind = 'cash_out' THEN
        PERFORM agents.errand('receipt', NEW.quote_id, NEW.customer_id, NEW.completed_at);
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER tell_ended AFTER UPDATE ON agents.cash_service
    FOR EACH ROW WHEN (OLD.state = 'prepared' AND NEW.state <> 'prepared')
    EXECUTE FUNCTION agents.tell_ended();

GRANT EXECUTE ON FUNCTION agents.report_closed(text, text, text, timestamptz),
    agents.reports_due(timestamptz, bigint),
    agents.refresh_levels(timestamptz, bigint, bigint, bigint) TO agents_write;
GRANT EXECUTE ON FUNCTION agents.public_outlet(agents.outlet, timestamptz, bigint),
    agents.find_outlets(bigint, bigint, bigint, text, bigint, timestamptz, bigint),
    agents.check_outlet(text, text, timestamptz, bigint) TO agents_read, agents_write;
