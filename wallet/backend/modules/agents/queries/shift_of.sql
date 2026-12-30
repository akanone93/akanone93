-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.outlet_id, s.party_id FROM agents.shift AS s WHERE s.shift_id = $1::text::uuid
LIMIT 1
