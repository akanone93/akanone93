-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The time by which the authority must be told of a confirmed fraud (RSK-104). Both facts are
-- written once: nobody moves a time, and nobody takes back that a report was sent.
CREATE TABLE risk.fraud_deadline (
    cause_id uuid NOT NULL,
    case_id uuid PRIMARY KEY REFERENCES risk.case_file (id),
    at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    alert_at timestamptz NOT NULL,
    due_at timestamptz NOT NULL,
    CHECK (at <= alert_at AND alert_at <= due_at)
);
CREATE INDEX fraud_deadline_to_alert ON risk.fraud_deadline (alert_at);
SELECT kit.keep('risk.fraud_deadline', 'history');

CREATE TABLE risk.fraud_report (
    cause_id uuid NOT NULL,
    case_id uuid PRIMARY KEY REFERENCES risk.fraud_deadline (case_id),
    report text NOT NULL CHECK (length(report) BETWEEN 1 AND 64),
    at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
SELECT kit.keep('risk.fraud_report', 'history');

-- The nightly recheck reads the decisions of one day (RSK-110).
CREATE INDEX decision_by_day ON risk.decision (at);
