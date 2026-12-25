-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT to_jsonb(s)::text FROM transfer.schedule s
WHERE s.id = $1 AND ($2::text IS NULL OR s.party_id = $2) AND s.mandate_id IS NOT NULL
LIMIT 1
