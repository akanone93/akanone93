-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- Items that need a decision (connectors.md §17): one of a kind for each call.

CREATE TABLE connector.open_item (
    cause_id uuid NOT NULL,
    id uuid PRIMARY KEY,
    connector_id text NOT NULL REFERENCES connector.registration,
    kind text NOT NULL CHECK (kind IN ('contradiction', 'outcome_unknown')),
    subject_ref uuid NOT NULL REFERENCES connector.call,
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'decided')),
    UNIQUE (subject_ref, kind)
);
SELECT kit.keep('connector.open_item', 'state');
