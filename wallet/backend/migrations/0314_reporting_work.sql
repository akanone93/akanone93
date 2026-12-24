-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The work of a run, its lines, downloads and keys (RPT-013, RPT-020 to RPT-028).

ALTER TABLE report.run
    ADD COLUMN spec text NOT NULL DEFAULT '{}' CHECK (spec IS JSON OBJECT),
    ADD COLUMN family bytea NOT NULL DEFAULT ''::bytea,
    ADD COLUMN requested_by text NOT NULL DEFAULT 'schedule'
        CHECK (requested_by = 'schedule' OR requested_by ~ '^(stf|sch)_[0-9a-z]{26}$'),
    ADD COLUMN requested_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    ADD COLUMN data_as_of timestamptz,
    ADD COLUMN attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    ADD COLUMN lease_until timestamptz,
    ADD COLUMN file_ref text,
    ADD COLUMN parts integer CHECK (parts > 0),
    ADD COLUMN size_bytes bigint CHECK (size_bytes >= 0),
    ADD COLUMN expires_at timestamptz,
    ADD COLUMN supersedes uuid REFERENCES report.run (id),
    ADD COLUMN changed_lines bigint NOT NULL DEFAULT 0 CHECK (changed_lines >= 0),
    ADD COLUMN reason_code text CHECK (reason_code ~ '^[a-z][a-z0-9_]{0,63}$'),
    ADD COLUMN revision bigint NOT NULL DEFAULT 1,
    ADD CONSTRAINT run_file CHECK (file_ref IS NULL OR sha256 IS NOT NULL);
CREATE INDEX run_waiting ON report.run (requested_at, id) WHERE state IN ('queued', 'running');
CREATE INDEX run_newest ON report.run (requested_at DESC, id DESC);
CREATE INDEX run_family ON report.run (family, requested_at DESC) WHERE sha256 IS NOT NULL;
CREATE INDEX run_superseding ON report.run (supersedes);
CREATE INDEX run_expiring ON report.run (expires_at) WHERE state = 'ready';

CREATE OR REPLACE FUNCTION report.guard_run() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'queued' THEN
            RAISE EXCEPTION 'a run begins queued' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF TG_OP = 'DELETE'
        OR (NEW.id, NEW.definition_code, NEW.definition_version, NEW.period_from,
            NEW.period_to, NEW.request_digest, NEW.spec, NEW.family, NEW.requested_by,
            NEW.requested_at)
        IS DISTINCT FROM (OLD.id, OLD.definition_code, OLD.definition_version,
            OLD.period_from, OLD.period_to, OLD.request_digest, OLD.spec, OLD.family,
            OLD.requested_by, OLD.requested_at)
        -- A released file, its data time and what it corrects stay.
        OR (OLD.sha256 IS NOT NULL AND (NEW.sha256, NEW.line_count, NEW.file_ref, NEW.parts,
                NEW.size_bytes, NEW.data_as_of, NEW.supersedes, NEW.changed_lines,
                NEW.expires_at)
            IS DISTINCT FROM (OLD.sha256, OLD.line_count, OLD.file_ref, OLD.parts,
                OLD.size_bytes, OLD.data_as_of, OLD.supersedes, OLD.changed_lines,
                OLD.expires_at))
        OR (OLD.data_as_of IS NOT NULL AND NEW.data_as_of IS DISTINCT FROM OLD.data_as_of)
        OR NEW.attempts < OLD.attempts
        OR (OLD.state, NEW.state) NOT IN (('queued', 'running'), ('queued', 'cancelled'),
            ('running', 'running'), ('running', 'ready'), ('running', 'blocked'),
            ('running', 'failed'), ('running', 'cancelled'), ('blocked', 'queued'),
            ('failed', 'queued'), ('ready', 'expired')) THEN
        RAISE EXCEPTION 'a run does not change so' USING ERRCODE = 'WC003';
    END IF;
    NEW.revision := OLD.revision + 1;
    RETURN NEW;
END $$;

CREATE TABLE report.run_line (
    run_id uuid NOT NULL REFERENCES report.run (id),
    n bigint NOT NULL CHECK (n > 0),
    line_key text NOT NULL,
    business_date date,
    category text,
    currency text,
    amount bigint,
    records bigint NOT NULL,
    party_id text,
    detail text,
    cause_id uuid NOT NULL,
    PRIMARY KEY (run_id, n),
    UNIQUE (run_id, line_key)
);
-- Lines are taken once, before the data time is set; a released report gets no more.
CREATE FUNCTION report.guard_line() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM report.run r
        WHERE r.id = NEW.run_id AND r.state = 'running' AND r.data_as_of IS NULL) THEN
        RAISE EXCEPTION 'the lines of this run are fixed' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER line_guard BEFORE INSERT ON report.run_line
    FOR EACH ROW EXECUTE FUNCTION report.guard_line();
SELECT kit.keep('report.run_line', 'history');

CREATE TABLE report.run_difference (
    run_id uuid NOT NULL REFERENCES report.run (id),
    line_key text NOT NULL,
    change text NOT NULL CHECK (change IN ('added', 'removed', 'changed')),
    before_amount bigint,
    after_amount bigint,
    before_records bigint,
    after_records bigint,
    cause_id uuid NOT NULL,
    PRIMARY KEY (run_id, line_key)
);
SELECT kit.keep('report.run_difference', 'history');

CREATE TABLE report.run_request (
    run_id uuid NOT NULL REFERENCES report.run (id),
    staff_id text NOT NULL,
    at timestamptz NOT NULL,
    personal boolean NOT NULL,
    reason bytea,
    cause_id uuid NOT NULL,
    CHECK (NOT personal OR reason IS NOT NULL)
);
CREATE INDEX run_request_of ON report.run_request (run_id);
SELECT kit.keep('report.run_request', 'history');

CREATE TABLE report.download (
    run_id uuid NOT NULL REFERENCES report.run (id),
    staff_id text NOT NULL,
    key uuid NOT NULL,
    position integer NOT NULL CHECK (position >= 0),
    at timestamptz NOT NULL,
    reason bytea NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (staff_id, key, position)
);
CREATE INDEX download_of ON report.download (run_id, staff_id, position);
SELECT kit.keep('report.download', 'history');

CREATE TABLE report.sent (
    run_id uuid NOT NULL REFERENCES report.run (id),
    receiver text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (run_id, receiver)
);
SELECT kit.keep('report.sent', 'history');

CREATE TABLE report.request_key (
    caller text NOT NULL,
    operation text NOT NULL,
    key uuid NOT NULL,
    content bytea NOT NULL CHECK (length(content) = 32),
    answer text,
    cause_id uuid NOT NULL,
    PRIMARY KEY (caller, operation, key)
);
SELECT kit.keep('report.request_key', 'state');

-- At most p_max runs work at once, the oldest first. A run whose task stopped is taken again,
-- and fails when its attempts are used (RPT-021, RPT-023).
CREATE FUNCTION report.claim(p_now bigint, p_max integer, p_lease bigint, p_attempts integer)
RETURNS TABLE (run uuid, became text, attempt integer)
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    moment timestamptz := timestamptz 'epoch' + p_now * interval '1 millisecond';
BEGIN
    PERFORM pg_advisory_xact_lock(7310, 1);
    RETURN QUERY UPDATE report.run r SET state = 'failed', reason_code = 'attempts_used',
            lease_until = NULL
        WHERE r.state = 'running' AND r.lease_until <= moment AND r.attempts >= p_attempts
        RETURNING r.id, r.state, r.attempts;
    IF (SELECT count(*) FROM report.run r
        WHERE r.state = 'running' AND r.lease_until > moment) >= p_max THEN
        RETURN;
    END IF;
    RETURN QUERY UPDATE report.run r SET state = 'running', attempts = r.attempts + 1,
            lease_until = moment + p_lease * interval '1 millisecond'
        WHERE r.id = (SELECT q.id FROM report.run q
            WHERE q.state = 'queued' OR (q.state = 'running' AND q.lease_until <= moment)
            ORDER BY q.requested_at, q.id LIMIT 1 FOR UPDATE SKIP LOCKED)
        RETURNING r.id, r.state, r.attempts;
END $$;
GRANT EXECUTE ON FUNCTION report.claim(bigint, integer, bigint, integer) TO report_write;
