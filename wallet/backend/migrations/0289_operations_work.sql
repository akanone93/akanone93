-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The last known value of each entry of a system page, so that a source that does not
-- answer is shown as not known with the time of this value (OPS-080, 082).
CREATE TABLE operations.system_value (
    area text NOT NULL,
    name text NOT NULL,
    state text NOT NULL,
    job_id text,
    seen_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    PRIMARY KEY (area, name)
);
SELECT kit.keep('operations.system_value', 'state');

-- Daily work (OPS-090 to 092, QLT-044). One checklist for each role and business day.
CREATE TABLE operations.checklist (
    role text NOT NULL,
    business_date text NOT NULL,
    signer text NOT NULL,
    points text[] NOT NULL CHECK (cardinality(points) BETWEEN 1 AND 50),
    results text[] NOT NULL,
    signed_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    PRIMARY KEY (role, business_date),
    CHECK (cardinality(points) = cardinality(results))
);
SELECT kit.keep('operations.checklist', 'history');

CREATE TABLE operations.checklist_alert (
    role text NOT NULL,
    business_date text NOT NULL,
    cause_id uuid NOT NULL,
    PRIMARY KEY (role, business_date)
);
SELECT kit.keep('operations.checklist_alert', 'history');

-- The text of a note is kept by the store of private texts; only its ID stands here.
CREATE TABLE operations.shift_note (
    id uuid PRIMARY KEY,
    team text NOT NULL,
    shift text NOT NULL,
    note text NOT NULL,
    author text NOT NULL,
    acknowledged_by text CHECK (acknowledged_by <> author),
    written_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX shift_note_team ON operations.shift_note (team, written_at DESC);
SELECT kit.keep('operations.shift_note', 'state');

CREATE TABLE operations.announcement (
    id uuid PRIMARY KEY,
    audience text[] NOT NULL CHECK (cardinality(audience) BETWEEN 1 AND 20),
    sealed bytea NOT NULL,
    start_at timestamptz NOT NULL,
    end_at timestamptz NOT NULL CHECK (end_at > start_at),
    must_acknowledge boolean NOT NULL,
    author text NOT NULL,
    cause_id uuid NOT NULL
);
CREATE INDEX announcement_end ON operations.announcement (end_at);
SELECT kit.keep('operations.announcement', 'history');

-- Who declared a link: it is confirmed when the person and another one both declared it.
-- An unconfirmed link closes the record already.
ALTER TABLE operations.staff_link ADD COLUMN declared_by text;
CREATE INDEX staff_link_person ON operations.staff_link (person_id, party_id);

-- One probe movement for each minute (QLT-044).
CREATE TABLE operations.probe (
    minute bigint PRIMARY KEY,
    cause_id uuid NOT NULL
);
SELECT kit.keep('operations.probe', 'history');

-- Exports (OPS-100 to 102). The file is kept sealed and leaves only to its owner before it
-- expires, whoever asks the database for a download.
CREATE TABLE operations.export (
    id uuid PRIMARY KEY,
    owner text NOT NULL,
    kind text NOT NULL,
    row_count integer NOT NULL CHECK (row_count BETWEEN 0 AND 100000),
    state text NOT NULL DEFAULT 'ready' CHECK (state IN ('ready', 'expired')),
    sealed bytea,
    digest bytea NOT NULL,
    size bigint NOT NULL CHECK (size BETWEEN 1 AND 1048576),
    expires_at timestamptz NOT NULL,
    cause_id uuid NOT NULL,
    CHECK ((state = 'ready') = (sealed IS NOT NULL)),
    CHECK (expires_at <= transaction_timestamp() + interval '7 days')
);
CREATE INDEX export_owner ON operations.export (owner, id);
CREATE INDEX export_expiry ON operations.export (expires_at) WHERE state = 'ready';
SELECT kit.keep('operations.export', 'state');

CREATE TABLE operations.export_download (
    id uuid PRIMARY KEY,
    export_id uuid NOT NULL REFERENCES operations.export (id),
    person_id text NOT NULL,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
CREATE INDEX export_download_export ON operations.export_download (export_id);
SELECT kit.keep('operations.export_download', 'history');

CREATE FUNCTION operations.guard_download() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF NOT EXISTS (SELECT FROM operations.export AS e WHERE e.id = NEW.export_id
            AND e.owner = NEW.person_id AND e.state = 'ready'
            AND e.expires_at > transaction_timestamp()) THEN
        RETURN NULL;
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_download BEFORE INSERT ON operations.export_download
    FOR EACH ROW EXECUTE FUNCTION operations.guard_download();

-- Bulk actions (OPS-103, 104): the rows are fixed with the preparation; each gets one result.
CREATE TABLE operations.bulk (
    id uuid PRIMARY KEY,
    preparer text NOT NULL,
    action text NOT NULL,
    class smallint NOT NULL CHECK (class BETWEEN 2 AND 4),
    file_hash bytea NOT NULL CHECK (length(file_hash) = 32),
    row_count integer NOT NULL CHECK (row_count BETWEEN 1 AND 100000),
    change_id text NOT NULL,
    state text NOT NULL DEFAULT 'prepared' CHECK (state IN ('prepared', 'approved', 'done')),
    approver text CHECK (approver <> preparer),
    cause_id uuid NOT NULL,
    CHECK ((state = 'prepared') = (approver IS NULL))
);
SELECT kit.keep('operations.bulk', 'state');

CREATE TABLE operations.bulk_row (
    bulk_id uuid NOT NULL REFERENCES operations.bulk (id),
    line integer NOT NULL CHECK (line >= 1),
    subject_id text NOT NULL,
    party_id text NOT NULL,
    result text NOT NULL DEFAULT 'pending'
        CHECK (result IN ('pending', 'done') OR result ~ '^WLT-[0-9]{4}$'),
    cause_id uuid NOT NULL,
    PRIMARY KEY (bulk_id, line),
    UNIQUE (bulk_id, subject_id)
);
SELECT kit.keep('operations.bulk_row', 'state');

CREATE FUNCTION operations.guard_bulk() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
BEGIN
    IF (NEW.id, NEW.preparer, NEW.action, NEW.class, NEW.file_hash, NEW.row_count,
            NEW.change_id)
        IS DISTINCT FROM (OLD.id, OLD.preparer, OLD.action, OLD.class, OLD.file_hash,
            OLD.row_count, OLD.change_id)
        OR (OLD.approver IS NOT NULL AND NEW.approver IS DISTINCT FROM OLD.approver)
        OR (OLD.state, NEW.state) NOT IN (('prepared', 'approved'), ('approved', 'done'))
    THEN
        RAISE EXCEPTION 'the bulk action cannot change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_bulk BEFORE UPDATE ON operations.bulk
    FOR EACH ROW EXECUTE FUNCTION operations.guard_bulk();

-- No row is added to a bulk action that is approved, none is changed but by its one result,
-- and none gets a result before the approval.
CREATE FUNCTION operations.guard_bulk_row() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp AS $$
DECLARE
    found operations.bulk;
BEGIN
    SELECT b.* INTO found FROM operations.bulk AS b WHERE b.id = NEW.bulk_id;
    IF TG_OP = 'INSERT' THEN
        IF found.state <> 'prepared' OR NEW.result <> 'pending'
            OR NEW.line > found.row_count THEN
            RAISE EXCEPTION 'the rows are fixed' USING ERRCODE = 'WC003';
        END IF;
    ELSIF found.state <> 'approved' OR OLD.result <> 'pending'
        OR (NEW.bulk_id, NEW.line, NEW.subject_id, NEW.party_id)
            IS DISTINCT FROM (OLD.bulk_id, OLD.line, OLD.subject_id, OLD.party_id) THEN
        RAISE EXCEPTION 'the row cannot change so' USING ERRCODE = 'WC003';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER guard_bulk_row BEFORE INSERT OR UPDATE ON operations.bulk_row
    FOR EACH ROW EXECUTE FUNCTION operations.guard_bulk_row();

-- That the customer stood at the counter, for one view (OPS-105). Never the value shown.
CREATE TABLE operations.presence (
    view_id uuid PRIMARY KEY REFERENCES operations.view (id),
    method text NOT NULL CHECK (method IN ('app_code', 'document_number')),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL
);
SELECT kit.keep('operations.presence', 'history');
