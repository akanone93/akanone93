-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Reports of suspicion (RPT-040 to RPT-042). They stand apart from all other runs and
-- returns, so that no list, count, page or export of those can show one. The submission of
-- such a report has the UUID of its run.

CREATE TABLE report.sar_counter (
    year integer PRIMARY KEY CHECK (year BETWEEN 2000 AND 9999),
    last integer NOT NULL CHECK (last BETWEEN 1 AND 999999),
    cause_id uuid NOT NULL
);
CREATE FUNCTION report.guard_sar_counter() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (TG_OP = 'INSERT' AND NEW.last <> 1)
        OR (TG_OP = 'UPDATE' AND (NEW.year <> OLD.year OR NEW.last <> OLD.last + 1)) THEN
        RAISE EXCEPTION 'numbers have no gap' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
-- An upsert fires the insert trigger also where the row exists: only a row that is really
-- added is judged.
CREATE TRIGGER sar_counter_added AFTER INSERT ON report.sar_counter
    FOR EACH ROW EXECUTE FUNCTION report.guard_sar_counter();
CREATE TRIGGER sar_counter_moved BEFORE UPDATE ON report.sar_counter
    FOR EACH ROW EXECUTE FUNCTION report.guard_sar_counter();
SELECT kit.keep('report.sar_counter', 'state');

CREATE TABLE report.sar (
    id uuid PRIMARY KEY,
    case_id text NOT NULL UNIQUE CHECK (case_id ~ '^cas_[0-9a-z]{26}$'),
    year integer NOT NULL REFERENCES report.sar_counter (year),
    counter integer NOT NULL,
    number text NOT NULL,
    parties text[] NOT NULL CHECK (cardinality(parties) BETWEEN 1 AND 100),
    due_at timestamptz NOT NULL,
    content bytea NOT NULL,
    sha256 bytea NOT NULL CHECK (length(sha256) = 32),
    preparer text NOT NULL CHECK (preparer ~ '^stf_'),
    reason bytea NOT NULL,
    prepared_at timestamptz NOT NULL,
    approver text CHECK (approver ~ '^stf_'),
    state text NOT NULL CHECK (state IN ('prepared', 'approved', 'sending', 'submitted')),
    send_ref text,
    sending_since timestamptz,
    receipt_ref text CHECK (length(receipt_ref) BETWEEN 1 AND 200),
    submitted_at timestamptz,
    alerted boolean NOT NULL DEFAULT false,
    told boolean NOT NULL DEFAULT false,
    revision bigint NOT NULL DEFAULT 1,
    cause_id uuid NOT NULL,
    UNIQUE (year, counter),
    CHECK (number = 'STR-' || year::text || '-' || lpad(counter::text, 6, '0')),
    CHECK (approver <> preparer),
    CHECK ((state = 'prepared') = (approver IS NULL)),
    CHECK (state <> 'sending' OR (sending_since IS NOT NULL AND send_ref IS NOT NULL)),
    CHECK ((state = 'submitted') = (receipt_ref IS NOT NULL)),
    CHECK ((state = 'submitted') = (submitted_at IS NOT NULL))
);
CREATE INDEX sar_unsent ON report.sar (id)
    WHERE state IN ('approved', 'sending') AND send_ref IS NOT NULL;
CREATE INDEX sar_untold ON report.sar (id) WHERE NOT told;

CREATE FUNCTION report.guard_sar() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        -- The number is the one just taken, and the one before it exists.
        IF NEW.state <> 'prepared'
            OR NEW.counter IS DISTINCT FROM
                (SELECT c.last FROM report.sar_counter c WHERE c.year = NEW.year)
            OR (NEW.counter > 1 AND NOT EXISTS (SELECT 1 FROM report.sar s
                WHERE s.year = NEW.year AND s.counter = NEW.counter - 1)) THEN
            RAISE EXCEPTION 'a report begins prepared with the next number'
                USING ERRCODE = 'WC003';
        END IF;
        RETURN NEW;
    END IF;
    IF TG_OP = 'DELETE'
        OR (NEW.id, NEW.case_id, NEW.year, NEW.counter, NEW.number, NEW.parties, NEW.due_at,
            NEW.content, NEW.sha256, NEW.preparer, NEW.reason, NEW.prepared_at)
        IS DISTINCT FROM (OLD.id, OLD.case_id, OLD.year, OLD.counter, OLD.number, OLD.parties,
            OLD.due_at, OLD.content, OLD.sha256, OLD.preparer, OLD.reason, OLD.prepared_at)
        OR (OLD.approver IS NOT NULL AND NEW.approver IS DISTINCT FROM OLD.approver)
        OR (OLD.send_ref IS NOT NULL AND NEW.send_ref IS DISTINCT FROM OLD.send_ref)
        OR (OLD.state = 'submitted' AND (NEW.state, NEW.receipt_ref, NEW.submitted_at,
                NEW.sending_since)
            IS DISTINCT FROM (OLD.state, OLD.receipt_ref, OLD.submitted_at, OLD.sending_since))
        OR (NEW.state <> OLD.state AND (OLD.state, NEW.state) NOT IN
            (('prepared', 'approved'), ('approved', 'sending'), ('sending', 'submitted'),
            ('sending', 'approved'))) THEN
        RAISE EXCEPTION 'a report of suspicion does not change so' USING ERRCODE = 'WC003';
    END IF;
    NEW.revision := OLD.revision + 1;
    RETURN NEW;
END $$;
CREATE TRIGGER sar_guard BEFORE INSERT OR UPDATE OR DELETE ON report.sar
    FOR EACH ROW EXECUTE FUNCTION report.guard_sar();
SELECT kit.keep('report.sar', 'state');
