-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.outlet_id, r.helper_outlet_id FROM agents.rebalance AS r
WHERE r.request_id = $1::text::uuid
LIMIT 1
