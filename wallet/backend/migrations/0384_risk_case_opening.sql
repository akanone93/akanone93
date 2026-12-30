-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Who has opened a case by hand, and why (W-0022, P1 15). Rows are only added.
CREATE TABLE risk.case_opening (
    cause_id uuid NOT NULL,
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    case_id uuid NOT NULL REFERENCES risk.case_file (id),
    staff text NOT NULL CHECK (staff ~ '^stf_'),
    reason_code text NOT NULL CHECK (reason_code <> ''),
    at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
CREATE INDEX case_opening_case ON risk.case_opening (case_id);
SELECT kit.keep('risk.case_opening', 'history');
