-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Conformance reports (connectors.md §2.7, CNX-100), the status as the lists show it, filters
-- of the call log, and a file brought by hand, which is read before it is taken in.

CREATE TABLE connector.conformance_report (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    connector_name text NOT NULL CHECK (connector_name <> ''),
    version text NOT NULL,
    build_id text NOT NULL CHECK (build_id ~ '^[0-9a-f]{64}$'),
    behaviour_hash text NOT NULL CHECK (behaviour_hash ~ '^[0-9a-f]{64}$'),
    against text NOT NULL CHECK (against IN ('simulator', 'test-system')),
    passed boolean NOT NULL,
    finished_at timestamptz NOT NULL,
    report jsonb NOT NULL,
    -- One failed or missing case makes a report failed (CNX-100).
    CHECK (NOT passed OR (jsonb_array_length(report -> 'cases') > 0
        AND NOT jsonb_path_exists(report,
            '$.cases[*] ? (@.result != "CONNECTOR_REPORT_RESULT_PASSED")'))),
    CHECK (passed = (report ->> 'result' = 'CONNECTOR_REPORT_RESULT_PASSED'))
);
CREATE INDEX report_named ON connector.conformance_report (connector_name, id);
CREATE INDEX report_proving ON connector.conformance_report
    (build_id, behaviour_hash, version, finished_at) WHERE passed;
SELECT kit.keep('connector.conformance_report', 'history');

CREATE INDEX registration_types ON connector.registration USING gin (types);
CREATE INDEX call_owned ON connector.call (owner, id);
CREATE INDEX call_state ON connector.call (state, id);
CREATE INDEX call_class ON connector.call (class, id);
CREATE INDEX call_of_movement ON connector.call (movement_id) WHERE movement_id IS NOT NULL;
CREATE INDEX call_created ON connector.call (created_at);

CREATE OR REPLACE FUNCTION connector.status_json(p_connector text) RETURNS text
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp AS $$
    SELECT jsonb_strip_nulls(jsonb_build_object('connectorId', r.connector_id, 'types', r.types,
        'use', 'CONNECTOR_USE_' || upper(r.use), 'version', r.version,
        'state', 'CONNECTOR_HEALTH_STATE_' || upper(h.state),
        'reason', 'CONNECTOR_HEALTH_REASON_' || upper(h.reason),
        'since', connector.instant(h.since), 'checkedAt', connector.instant(h.checked_at),
        'holdCallbacks', nullif(h.hold_callbacks, false),
        'breakers', (SELECT jsonb_agg(jsonb_strip_nulls(jsonb_build_object('scope', b.operation,
                'state', 'CONNECTOR_BREAKER_STATE_' || upper(b.state),
                'openedAt', connector.instant(b.since),
                'nextProbeAt', connector.instant(b.next_probe_at))) ORDER BY b.operation)
            FROM connector.breaker AS b
            WHERE b.connector_id = r.connector_id AND b.state <> 'passing'),
        'openCalls', (SELECT nullif(count(*), 0) FROM connector.call AS c
            WHERE c.connector_id = r.connector_id
                AND c.state IN ('waiting', 'sending', 'accepted', 'unknown')),
        'credentials', (SELECT jsonb_agg(jsonb_strip_nulls(jsonb_build_object('name', k.name,
                'format', k.format, 'fingerprint', k.fingerprint,
                'state', 'CONNECTOR_CREDENTIAL_STATE_' || upper(k.state),
                'validFrom', connector.instant(k.valid_from),
                'expiresAt', connector.instant(k.expires_at),
                'testedAt', connector.instant(k.tested_at), 'changeId', k.change_id))
                ORDER BY k.name, k.fingerprint)
            FROM connector.credential AS k
            WHERE k.connector_id = r.connector_id AND k.state <> 'removed')))::text
    FROM connector.registration AS r JOIN connector.health AS h USING (connector_id)
    WHERE r.connector_id = p_connector;
$$;

-- Takes what was read from a file brought by hand. 'bad' for one that fails a check, repeats a
-- number or leaves a gap: the caller then places it as a fetched one.
CREATE FUNCTION connector.read_brought(p_id uuid, p_read text) RETURNS text
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE f connector.file; n record; v_last bigint;
BEGIN
    SELECT * INTO f FROM connector.file WHERE id = p_id FOR UPDATE;
    SELECT * INTO n FROM jsonb_to_record(p_read::jsonb) AS n (size bigint, file_number bigint,
        previous_number bigint, line_count bigint, header jsonb, faults jsonb);
    SELECT greatest(connector.last_number(f.connector_id, f.kind), (SELECT max(o.file_number)
        FROM connector.file AS o WHERE o.connector_id = f.connector_id AND o.kind = f.kind
            AND o.id <> f.id AND o.state IN ('received', 'waiting', 'processing')
            AND o.file_number > 0)) INTO v_last;
    IF jsonb_array_length(n.faults) > 0 OR n.file_number > v_last + 1
        OR n.file_number <= connector.last_number(f.connector_id, f.kind)
        OR EXISTS (SELECT 1 FROM connector.file AS o WHERE o.connector_id = f.connector_id
            AND o.kind = f.kind AND o.id <> f.id
            AND o.state IN ('received', 'waiting', 'processing', 'processed', 'changed')
            AND (o.file_number = n.file_number OR o.name = f.name)) THEN
        RETURN 'bad';
    END IF;
    UPDATE connector.file SET size = n.size, file_number = n.file_number,
        previous_number = n.previous_number, line_count = n.line_count, header = n.header
    WHERE id = p_id AND state = 'received';
    RETURN 'ok';
END;
$$;
GRANT EXECUTE ON FUNCTION connector.read_brought(uuid, text) TO connector_write;
