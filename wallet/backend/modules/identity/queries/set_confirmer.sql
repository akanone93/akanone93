-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.confirmer (party_id, outlet_id, state, changed_by, second)
VALUES ($1, $2, 'active', $3, $4)
ON CONFLICT (party_id) DO UPDATE SET outlet_id = excluded.outlet_id, state = 'active',
    since = transaction_timestamp(), ended_at = NULL, changed_by = excluded.changed_by, second = excluded.second
WHERE confirmer.state = 'ended' OR confirmer.outlet_id <> excluded.outlet_id
