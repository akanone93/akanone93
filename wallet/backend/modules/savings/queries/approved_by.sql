-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT d.party_id::text FROM savings.decision AS d
WHERE d.request_id = $1 AND d.approve ORDER BY d.party_id LIMIT 100
