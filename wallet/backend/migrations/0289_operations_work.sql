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
