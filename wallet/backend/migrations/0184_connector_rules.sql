-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- What a registration narrows beside its operations (connectors.md §15.1), and the list of
-- results that no owner has stored after a day (CNX-019).

ALTER TABLE connector.registration ADD COLUMN rules jsonb NOT NULL DEFAULT '{}'
    CHECK (jsonb_typeof(rules) = 'object');

CREATE INDEX call_not_handed ON connector.call (finished_at)
    WHERE finished_at IS NOT NULL AND handed_over_at IS NULL;
