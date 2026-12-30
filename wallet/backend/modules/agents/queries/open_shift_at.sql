-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT true FROM agents.shift AS s
WHERE s.party_id = $1 AND s.outlet_id = $2 AND s.closed_at IS NULL
LIMIT 1
