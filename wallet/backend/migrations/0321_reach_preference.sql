-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What a customer has chosen (reach.md §2.2), as far as USSD needs it: whether the customer
-- wants USSD. Empty counts as the country pack says (RCH-064).

CREATE TABLE reach.preference (
    party_id uuid PRIMARY KEY,
    ussd text CHECK (ussd IN ('on', 'off')),
    updated_at timestamptz NOT NULL DEFAULT date_trunc('milliseconds', clock_timestamp()),
    cause_id uuid NOT NULL
);
SELECT kit.keep('reach.preference', 'state');
