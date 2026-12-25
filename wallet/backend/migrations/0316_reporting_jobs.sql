-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What the jobs of the module need: one pass at a time, notices that are repeated until
-- they are taken, files that are removed once, and the days that the night has done
-- (RPT-008, RPT-028, RPT-036).

CREATE TABLE report.job_lease (
    job text PRIMARY KEY CHECK (job ~ '^[a-z][a-z_]{0,31}$'),
    held_until timestamptz NOT NULL,
    holder uuid NOT NULL,
    cause_id uuid NOT NULL
);
SELECT kit.keep('report.job_lease', 'state');

-- A scheduled run whose receivers were all dealt with.
CREATE TABLE report.notified (
    run_id uuid PRIMARY KEY REFERENCES report.run (id),
    cause_id uuid NOT NULL
);
SELECT kit.keep('report.notified', 'history');
CREATE INDEX run_scheduled ON report.run (requested_at, id)
    WHERE state = 'ready' AND starts_with(requested_by, 'sch_');

-- An expired run whose parts are gone from the store.
CREATE TABLE report.file_gone (
    run_id uuid PRIMARY KEY REFERENCES report.run (id),
    cause_id uuid NOT NULL
);
SELECT kit.keep('report.file_gone', 'history');
CREATE INDEX run_expired ON report.run (id) WHERE state = 'expired';

CREATE TABLE report.nightly (
    day date PRIMARY KEY,
    cause_id uuid NOT NULL
);
SELECT kit.keep('report.nightly', 'history');

ALTER TABLE report.submission
    ADD COLUMN submitted_at timestamptz,
    ADD CONSTRAINT submission_time CHECK ((state = 'submitted') = (submitted_at IS NOT NULL));

-- A file that is owed to an authority and not yet sent does not expire.
CREATE FUNCTION report.guard_expiry() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM report.submission s
        WHERE s.report_id = NEW.id AND s.state <> 'submitted') THEN
        RAISE EXCEPTION 'a return still needs this file' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER run_owed BEFORE UPDATE ON report.run
    FOR EACH ROW WHEN (NEW.state = 'expired') EXECUTE FUNCTION report.guard_expiry();

-- A sent return has its time of sending, whoever writes.
CREATE FUNCTION report.time_submission() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    NEW.submitted_at := coalesce(NEW.submitted_at, transaction_timestamp());
    RETURN NEW;
END $$;
CREATE TRIGGER submission_time BEFORE UPDATE ON report.submission
    FOR EACH ROW WHEN (NEW.state = 'submitted') EXECUTE FUNCTION report.time_submission();
