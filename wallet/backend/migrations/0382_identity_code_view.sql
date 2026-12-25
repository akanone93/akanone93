-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Who has seen the masked name behind a shown code (W-0022, P1 9). Rows are only added.
CREATE TABLE identity.code_view (
    cause_id uuid NOT NULL,
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    recovery_id uuid NOT NULL REFERENCES identity.recovery (id),
    party_id uuid NOT NULL,
    staff_id uuid NOT NULL,
    reason_code text NOT NULL CHECK (reason_code <> ''),
    at timestamptz NOT NULL DEFAULT transaction_timestamp()
);
COMMENT ON TABLE identity.code_view IS 'Views of the name behind a shown code.';
CREATE INDEX code_view_recovery ON identity.code_view (recovery_id);
CREATE INDEX code_view_party ON identity.code_view (party_id, at);
CREATE INDEX code_view_staff ON identity.code_view (staff_id, at);
SELECT kit.keep('identity.code_view', 'history');
