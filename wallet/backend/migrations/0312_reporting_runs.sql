-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Runs and returns. What protects a released figure and an approved file stands here, so
-- that it holds whoever writes (document §3).

CREATE TABLE reporting.run (
    id uuid PRIMARY KEY,
    definition_code text NOT NULL CHECK (definition_code ~ '^[a-z][a-z0-9_]{0,63}$'),
    definition_version integer NOT NULL CHECK (definition_version > 0),
    period_from date NOT NULL,
    period_to date NOT NULL CHECK (period_to >= period_from),
    request_digest bytea NOT NULL CHECK (length(request_digest) = 32),
    state text NOT NULL CHECK (state IN
        ('queued', 'running', 'ready', 'blocked', 'failed', 'cancelled', 'expired')),
    sha256 bytea CHECK (length(sha256) = 32),
    line_count bigint CHECK (line_count >= 0),
    cause_id uuid NOT NULL,
    -- Only a finished run names a file: a part of one is never readable (RPT-023).
    CHECK ((state IN ('ready', 'expired')) = (sha256 IS NOT NULL)),
    CHECK ((sha256 IS NULL) = (line_count IS NULL))
);
-- The same request has one run that lives (RPT-024).
CREATE UNIQUE INDEX run_once ON reporting.run (request_digest)
    WHERE state IN ('queued', 'running', 'ready');

CREATE FUNCTION reporting.guard_run() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'queued' THEN
            RAISE EXCEPTION 'a run begins queued' USING ERRCODE = 'WC003';
        END IF;
    ELSIF TG_OP = 'DELETE'
        OR (NEW.id, NEW.definition_code, NEW.definition_version, NEW.period_from,
            NEW.period_to, NEW.request_digest)
        IS DISTINCT FROM (OLD.id, OLD.definition_code, OLD.definition_version,
            OLD.period_from, OLD.period_to, OLD.request_digest)
        OR (OLD.sha256 IS NOT NULL AND (NEW.sha256, NEW.line_count)
            IS DISTINCT FROM (OLD.sha256, OLD.line_count))
        OR (OLD.state, NEW.state) NOT IN (('queued', 'running'), ('queued', 'cancelled'),
            ('running', 'ready'), ('running', 'blocked'), ('running', 'failed'),
            ('running', 'cancelled'), ('blocked', 'queued'), ('failed', 'queued'),
            ('ready', 'expired')) THEN
        RAISE EXCEPTION 'a run does not change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER run_guard BEFORE INSERT OR UPDATE OR DELETE ON reporting.run
    FOR EACH ROW EXECUTE FUNCTION reporting.guard_run();
SELECT kit.keep('reporting.run', 'state');

CREATE TABLE reporting.submission (
    id uuid PRIMARY KEY,
    obligation_code text NOT NULL CHECK (obligation_code ~ '^[a-z][a-z0-9_]{0,63}$'),
    due_at timestamptz NOT NULL,
    state text NOT NULL CHECK (state IN
        ('open', 'prepared', 'approved', 'sending', 'submitted', 'overdue')),
    report_id uuid REFERENCES reporting.run (id),
    sha256 bytea,
    preparer text CHECK (preparer ~ '^stf_'),
    approver text CHECK (approver ~ '^stf_'),
    receipt_ref text CHECK (length(receipt_ref) BETWEEN 1 AND 200),
    cause_id uuid NOT NULL,
    -- The calendar creates each obligation once (RPT-030).
    UNIQUE (obligation_code, due_at),
    CHECK ((report_id IS NULL) = (sha256 IS NULL) AND (report_id IS NULL) = (preparer IS NULL)),
    -- The maker does not approve, and nothing unprepared is approved (RPT-032).
    CHECK (approver IS NULL OR (preparer IS NOT NULL AND approver <> preparer)),
    CHECK (state <> 'open' OR report_id IS NULL),
    CHECK (state <> 'prepared' OR (report_id IS NOT NULL AND approver IS NULL)),
    CHECK (state NOT IN ('approved', 'sending', 'submitted') OR approver IS NOT NULL),
    -- Sent means there is a receipt (RPT-033).
    CHECK ((state = 'submitted') = (receipt_ref IS NOT NULL))
);
CREATE INDEX submission_due ON reporting.submission (due_at) WHERE state <> 'submitted';
CREATE INDEX submission_of_run ON reporting.submission (report_id);

CREATE FUNCTION reporting.guard_submission() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.state <> 'open' OR NEW.report_id IS NOT NULL THEN
            RAISE EXCEPTION 'an obligation begins open' USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    -- A sent return is kept as it is (RPT-036).
    IF TG_OP = 'DELETE' OR OLD.state = 'submitted'
        OR (NEW.id, NEW.obligation_code, NEW.due_at)
            IS DISTINCT FROM (OLD.id, OLD.obligation_code, OLD.due_at) THEN
        RAISE EXCEPTION 'a submission does not change so' USING ERRCODE = 'WC003';
    END IF;
    IF NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN (('open', 'prepared'),
        ('prepared', 'approved'), ('prepared', 'open'), ('approved', 'sending'),
        ('sending', 'submitted'), ('sending', 'approved'), ('open', 'overdue'),
        ('prepared', 'overdue'), ('approved', 'overdue'), ('sending', 'overdue'),
        ('overdue', 'submitted')) THEN
        RAISE EXCEPTION 'a submission does not change so' USING ERRCODE = 'WC003';
    END IF;
    -- An approval is for one file: while it stands, the file does not change.
    IF OLD.approver IS NOT NULL AND NEW.approver IS NOT NULL
        AND (NEW.report_id, NEW.sha256, NEW.preparer, NEW.approver)
            IS DISTINCT FROM (OLD.report_id, OLD.sha256, OLD.preparer, OLD.approver) THEN
        RAISE EXCEPTION 'an approved file does not change' USING ERRCODE = 'WC003';
    END IF;
    -- An approval is never given in the step that names or changes the file.
    IF OLD.approver IS NULL AND NEW.approver IS NOT NULL
        AND (NEW.report_id, NEW.sha256, NEW.preparer)
            IS DISTINCT FROM (OLD.report_id, OLD.sha256, OLD.preparer) THEN
        RAISE EXCEPTION 'approval is a step of its own' USING ERRCODE = 'WC003';
    END IF;
    -- Only the file of a finished run, by its own hash, can be attached.
    IF NEW.report_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM reporting.run r
        WHERE r.id = NEW.report_id AND r.sha256 = NEW.sha256 AND r.state = 'ready') THEN
        RAISE EXCEPTION 'no finished file with this hash' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER submission_guard BEFORE INSERT OR UPDATE OR DELETE ON reporting.submission
    FOR EACH ROW EXECUTE FUNCTION reporting.guard_submission();
SELECT kit.keep('reporting.submission', 'state');
