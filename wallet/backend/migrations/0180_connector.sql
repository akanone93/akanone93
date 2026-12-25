-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Connectors (connectors.md): what two people have signed for each external system, and its
-- health. The changes of use and state that §3.1 and §3.2 do not draw are refused here.

SELECT kit.add_module('connector');
SELECT kit.add_part('connector', '{connector}', '{}');

CREATE FUNCTION connector.instant(p timestamptz) RETURNS text
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT to_char(p AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"');
$$;
GRANT EXECUTE ON FUNCTION connector.instant(timestamptz) TO connector_write, connector_read;

CREATE TABLE connector.registration (
    cause_id uuid NOT NULL,
    connector_id text PRIMARY KEY CHECK (connector_id ~ '^[a-z0-9-]{3,40}$'),
    use text NOT NULL DEFAULT 'prepared'
        CHECK (use IN ('prepared', 'active', 'draining', 'retired')),
    types text[] NOT NULL CHECK (cardinality(types) > 0),
    document_id text NOT NULL CHECK (document_id ~ '^cfg_[0-9a-z]{26}$'),
    digest bytea NOT NULL CHECK (octet_length(digest) = 32),
    program text NOT NULL CHECK (program <> ''),
    gate text NOT NULL CHECK (gate <> '' AND gate <> program),
    version text NOT NULL CHECK (version <> ''),
    build_id bytea NOT NULL CHECK (octet_length(build_id) = 32),
    next_request_number bigint NOT NULL DEFAULT 1 CHECK (next_request_number > 0)
);

CREATE FUNCTION connector.guard_registration() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.use <> 'prepared' THEN
            RAISE EXCEPTION 'a connector begins prepared' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.connector_id <> OLD.connector_id OR OLD.use = 'retired'
        OR NEW.next_request_number < OLD.next_request_number
        OR (NEW.use <> OLD.use AND (OLD.use, NEW.use) NOT IN (('prepared', 'active'),
            ('active', 'draining'), ('draining', 'active'), ('draining', 'retired'),
            ('prepared', 'retired'))) THEN
        RAISE EXCEPTION 'this change of a connector is not permitted' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON connector.registration
    FOR EACH ROW EXECUTE FUNCTION connector.guard_registration();
SELECT kit.keep('connector.registration', 'state');

CREATE TABLE connector.operation (
    cause_id uuid NOT NULL,
    connector_id text NOT NULL REFERENCES connector.registration,
    name text NOT NULL CHECK (name <> ''),
    kind text NOT NULL CHECK (kind IN ('reading', 'effect', 'value')),
    main boolean NOT NULL,
    enquiry text NOT NULL CHECK (enquiry IN ('supported', 'reversal', 'statement_only')),
    consent boolean NOT NULL,
    purposes text[] NOT NULL,
    per_minute integer NOT NULL CHECK (per_minute > 0),
    -- Currency and largest amount in the smallest unit.
    amounts jsonb NOT NULL CHECK (jsonb_typeof(amounts) = 'object'),
    timeout_ms bigint NOT NULL CHECK (timeout_ms BETWEEN 10 AND 120000),
    not_found_after_ms bigint NOT NULL CHECK (not_found_after_ms >= 0),
    kept_for_ms bigint NOT NULL CHECK (kept_for_ms >= 86400000),
    expected_ms bigint NOT NULL CHECK (expected_ms > 0),
    PRIMARY KEY (connector_id, name),
    -- A request with money carries no purpose; every other one has one (CNX-022, CNX-026).
    CHECK ((kind = 'value') = (cardinality(purposes) = 0))
);
SELECT kit.keep('connector.operation', 'passing');

CREATE TABLE connector.health (
    cause_id uuid NOT NULL,
    connector_id text PRIMARY KEY REFERENCES connector.registration,
    state text NOT NULL DEFAULT 'closed'
        CHECK (state IN ('closed', 'healthy', 'degraded', 'paused')),
    reason text CHECK (reason IN ('breaker', 'down', 'limited', 'slow', 'hours', 'credential',
        'gate', 'manifest_differs', 'staff', 'stop_order', 'restored')),
    since timestamptz NOT NULL,
    checked_at timestamptz,
    good integer NOT NULL DEFAULT 0 CHECK (good >= 0),
    bad integer NOT NULL DEFAULT 0 CHECK (bad >= 0),
    hold_callbacks boolean NOT NULL DEFAULT false,
    changed_by text NOT NULL,
    note text,
    -- The subject of the events of a connector, whose ID no event subject may be.
    subject uuid NOT NULL GENERATED ALWAYS AS (md5(connector_id)::uuid) STORED,
    CHECK (state <> 'paused' OR reason IS NOT DISTINCT FROM 'staff'
        OR reason IS NOT DISTINCT FROM 'stop_order' OR reason IS NOT DISTINCT FROM 'restored'),
    CHECK (state = 'paused' OR NOT hold_callbacks)
);

CREATE FUNCTION connector.guard_health() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'closed' THEN
            RAISE EXCEPTION 'health begins closed' USING ERRCODE = 'WC003';
        END IF;
    ELSIF NEW.connector_id <> OLD.connector_id OR (NEW.state <> OLD.state
        AND (OLD.state, NEW.state) NOT IN (('closed', 'healthy'), ('closed', 'degraded'),
            ('healthy', 'degraded'), ('degraded', 'healthy'), ('healthy', 'closed'),
            ('degraded', 'closed'), ('healthy', 'paused'), ('degraded', 'paused'),
            ('closed', 'paused'), ('paused', 'closed'))) THEN
        RAISE EXCEPTION 'this change of health is not drawn' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER guard BEFORE INSERT OR UPDATE ON connector.health
    FOR EACH ROW EXECUTE FUNCTION connector.guard_health();
SELECT kit.keep('connector.health', 'state');

CREATE FUNCTION connector.status_json(p_connector text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('connectorId', r.connector_id, 'types', r.types,
        'use', 'CONNECTOR_USE_' || upper(r.use), 'version', r.version,
        'state', 'CONNECTOR_HEALTH_STATE_' || upper(h.state),
        'reason', 'CONNECTOR_HEALTH_REASON_' || upper(h.reason),
        'since', connector.instant(h.since)))::text
    FROM connector.registration AS r JOIN connector.health AS h USING (connector_id)
    WHERE r.connector_id = p_connector;
$$;
GRANT EXECUTE ON FUNCTION connector.status_json(text) TO connector_write, connector_read;
