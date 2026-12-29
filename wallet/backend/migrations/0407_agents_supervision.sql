-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Supervision, the work list of visits and the lists of staff (AGT-110, AGT-111).

CREATE INDEX service_by_completion ON agents.cash_service (outlet_id, completed_at)
    WHERE state = 'completed';
CREATE INDEX outlet_by_state ON agents.outlet (state, outlet_id);
CREATE INDEX visit_by_date ON agents.visit (planned_date, visit_id);
CREATE INDEX visit_of_outlet ON agents.visit (outlet_id, planned_date, visit_id);

CREATE FUNCTION agents.in_hours(p_hours jsonb, p_at timestamptz, p_offset bigint)
RETURNS boolean LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_array_length(p_hours) = 0 OR EXISTS (
        SELECT FROM jsonb_array_elements(p_hours) AS h
        CROSS JOIN LATERAL (SELECT (p_at AT TIME ZONE 'UTC')
            + make_interval(secs => p_offset) AS at) AS l
        WHERE (h->>'weekday')::integer = extract(isodow FROM l.at)
            AND l.at::time >= (h->>'fromTime')::time AND l.at::time < (h->>'toTime')::time);
$$;

-- One case for each outlet, measure and month, from figures of outlets alone.
CREATE FUNCTION agents.supervise(p_now timestamptz, p_offset bigint, p jsonb) RETURNS bigint
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH outlets AS (SELECT o.outlet_id, o.agent_id, o.hours, a.approved_at
        FROM agents.outlet AS o JOIN agents.agent AS a ON a.row_id = o.agent_row
        WHERE o.state <> 'closed' AND o.state <> 'setup' AND a.state IN ('active', 'suspended')),
    signals AS (SELECT s.outlet_id, s.kind, count(*) AS n FROM agents.signal AS s
        WHERE s.at > p_now - interval '30 days' GROUP BY s.outlet_id, s.kind),
    paid AS (SELECT c.outlet_id, count(*) AS n FROM agents.cash_service AS c
        WHERE c.state = 'completed' AND c.kind = 'cash_out' AND c.actor_id IS NOT NULL
            AND c.completed_at > p_now - interval '30 days' GROUP BY c.outlet_id),
    codes AS (SELECT o.outlet_id,
            coalesce((SELECT s.n FROM signals AS s WHERE s.outlet_id = o.outlet_id
                AND s.kind = 'code_failed'), 0) AS failed,
            coalesce((SELECT s.n FROM signals AS s WHERE s.outlet_id = o.outlet_id
                AND s.kind = 'code_ok'), 0)
            + coalesce((SELECT d.n FROM paid AS d WHERE d.outlet_id = o.outlet_id), 0) AS good
        FROM outlets AS o),
    breaches (outlet_id, agent_id, measure) AS (
        SELECT o.outlet_id, o.agent_id, 'inactivity' FROM outlets AS o
        WHERE o.approved_at <= p_now - make_interval(days => (p->>'inactive_days')::integer)
            AND NOT EXISTS (SELECT FROM agents.cash_service AS c
                WHERE c.outlet_id = o.outlet_id AND c.state = 'completed' AND c.completed_at
                    > p_now - make_interval(days => (p->>'inactive_days')::integer))
        UNION ALL
        SELECT o.outlet_id, o.agent_id, 'failed_codes' FROM outlets AS o
        JOIN codes AS k ON k.outlet_id = o.outlet_id
        WHERE k.failed + k.good >= (p->>'failed_code_minimum')::bigint
            AND k.failed * 100 > (p->>'failed_code_percent')::bigint * (k.failed + k.good)
        UNION ALL
        SELECT o.outlet_id, o.agent_id, s.kind || 's' FROM outlets AS o
        JOIN signals AS s ON s.outlet_id = o.outlet_id
        WHERE s.kind = 'complaint' AND s.n > (p->>'complaints')::bigint
            OR s.kind = 'distance' AND s.n > (p->>'distance_refusals')::bigint
        UNION ALL
        SELECT o.outlet_id, o.agent_id, 'outside_hours' FROM outlets AS o
        WHERE (SELECT count(*) FROM agents.cash_service AS c
            WHERE c.outlet_id = o.outlet_id AND c.state = 'completed'
                AND c.completed_at > p_now - interval '30 days'
                AND NOT agents.in_hours(o.hours, c.completed_at, p_offset))
            > (p->>'outside_hours')::bigint
        UNION ALL
        -- Float alone: the movements of cash services are not counted.
        SELECT o.outlet_id, o.agent_id, 'round_trips' FROM outlets AS o
        WHERE (SELECT count(*) FROM agents.float_flow AS f
            WHERE f.outlet_id = o.outlet_id AND f.net_minor > 0
                AND f.at > p_now - interval '30 days'
                AND NOT EXISTS (SELECT FROM agents.cash_service AS c
                    WHERE c.movement_id = f.movement_id)
                AND EXISTS (SELECT FROM agents.float_flow AS back
                    WHERE back.outlet_id = f.outlet_id AND back.net_minor = -f.net_minor
                        AND back.at BETWEEN f.at - interval '1 day' AND f.at + interval '1 day'
                        AND NOT EXISTS (SELECT FROM agents.cash_service AS c
                            WHERE c.movement_id = back.movement_id)))
            > (p->>'round_trips')::bigint)
    SELECT count(agents.errand('case', format('outlet %s %s %s', b.outlet_id, b.measure,
        to_char(p_now AT TIME ZONE 'UTC', 'YYYY-MM')), b.agent_id, p_now)) FROM breaches AS b;
$$;

-- An outlet without a performed visit for the interval enters the work list, once for each
-- last visit.
CREATE FUNCTION agents.visits_due(p_now timestamptz, p_interval bigint) RETURNS bigint
LANGUAGE sql SET search_path = pg_catalog, pg_temp AS $$
    WITH last AS (SELECT o.outlet_id, max(v.planned_date) AS seen,
            max(a.approved_at)::date AS approved
        FROM agents.outlet AS o
        JOIN agents.agent AS a ON a.row_id = o.agent_row
        LEFT JOIN agents.visit AS v ON v.outlet_id = o.outlet_id AND v.result <> 'planned'
        WHERE o.state NOT IN ('closed', 'setup') AND a.state IN ('active', 'suspended')
        GROUP BY o.outlet_id)
    SELECT count(agents.errand('visit_due', format('outlet %s visit due, last %s', l.outlet_id,
        coalesce(l.seen::text, 'never')), '', p_now))
    FROM last AS l
    -- Never visited counts from the approval of the agent.
    WHERE coalesce(l.seen, l.approved) < (p_now - make_interval(secs => p_interval))::date;
$$;

CREATE FUNCTION agents.agents_page(p_state text, p_class text, p_due timestamptz, p_after bigint)
RETURNS text LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH page AS (SELECT a.row_id, row_number() OVER (ORDER BY a.row_id) AS n
        FROM agents.agent AS a
        WHERE a.row_id > p_after AND (p_state IS NULL OR a.state = p_state)
            AND (p_class IS NULL OR a.class_code = p_class)
            AND (p_due IS NULL OR a.training_due_at < p_due)
        ORDER BY a.row_id LIMIT 51)
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'agents', coalesce(jsonb_agg(agents.record_json(p.row_id)::jsonb ORDER BY p.n)
            FILTER (WHERE p.n <= 50), '[]'),
        'nextPageToken', CASE WHEN count(*) > 50 THEN
            (SELECT l.row_id::text FROM page AS l WHERE l.n = 50) END))::text
    FROM page AS p;
$$;

CREATE FUNCTION agents.outlets_page(p_state text, p_agent text, p_after text)
RETURNS text LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH page AS (SELECT o.outlet_id, row_number() OVER (ORDER BY o.outlet_id) AS n
        FROM agents.outlet AS o
        WHERE o.outlet_id > p_after AND (p_state IS NULL OR o.state = p_state)
            AND (p_agent IS NULL OR o.agent_id = p_agent)
        ORDER BY o.outlet_id LIMIT 51)
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'outlets', coalesce(jsonb_agg(agents.outlet_json(p.outlet_id)::jsonb ORDER BY p.n)
            FILTER (WHERE p.n <= 50), '[]'),
        'nextPageToken', CASE WHEN count(*) > 50 THEN
            (SELECT l.outlet_id FROM page AS l WHERE l.n = 50) END))::text
    FROM page AS p;
$$;

CREATE FUNCTION agents.visits_page(p_outlet text, p_from date, p_after uuid)
RETURNS text LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    WITH page AS (SELECT v.visit_id, v.agent_row, v.outlet_id, v.kind, v.result,
            v.planned_date, row_number() OVER (ORDER BY v.planned_date, v.visit_id) AS n
        FROM agents.visit AS v
        WHERE (p_outlet IS NULL OR v.outlet_id = p_outlet)
            AND (p_from IS NULL OR v.planned_date >= p_from)
            AND (p_after IS NULL OR (v.planned_date, v.visit_id) > (
                SELECT w.planned_date, w.visit_id FROM agents.visit AS w
                WHERE w.visit_id = p_after))
        ORDER BY v.planned_date, v.visit_id LIMIT 51)
    SELECT jsonb_strip_nulls(jsonb_build_object(
        'visits', coalesce(jsonb_agg(jsonb_strip_nulls(jsonb_build_object(
                'visitId', p.visit_id, 'agentId', a.party_id, 'outletId', p.outlet_id,
                'kind', 'AGENT_VISIT_KIND_' || upper(p.kind),
                'result', 'AGENT_VISIT_RESULT_' || upper(p.result),
                'plannedDate', p.planned_date)) ORDER BY p.n)
            FILTER (WHERE p.n <= 50), '[]'),
        'nextPageToken', CASE WHEN count(*) > 50 THEN
            (SELECT l.visit_id::text FROM page AS l WHERE l.n = 50) END))::text
    FROM page AS p JOIN agents.agent AS a ON a.row_id = p.agent_row;
$$;

GRANT EXECUTE ON FUNCTION agents.in_hours(jsonb, timestamptz, bigint),
    agents.supervise(timestamptz, bigint, jsonb), agents.visits_due(timestamptz, bigint)
    TO agents_write;
GRANT EXECUTE ON FUNCTION agents.agents_page(text, text, timestamptz, bigint),
    agents.outlets_page(text, text, text), agents.visits_page(text, date, uuid)
    TO agents_read, agents_write;
