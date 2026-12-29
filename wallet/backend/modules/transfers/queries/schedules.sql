-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT to_jsonb(s)::text FROM transfer.schedule s
WHERE s.party_id = $1 AND s.id > $2 AND s.mandate_id IS NOT NULL
ORDER BY s.id LIMIT $3
