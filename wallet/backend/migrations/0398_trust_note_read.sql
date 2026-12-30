-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Each reading of the note of a report by staff leaves a record that nobody changes.
CREATE TABLE trust.note_read (
    id uuid PRIMARY KEY,
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    staff text NOT NULL CHECK (staff <> ''),
    report_id uuid NOT NULL REFERENCES trust.fraud_report (id),
    reason bytea NOT NULL,
    cause_id uuid NOT NULL);
CREATE INDEX note_read_report ON trust.note_read (report_id, at);
SELECT kit.keep('trust.note_read', 'history');
