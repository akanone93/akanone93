-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT min(e.booked_on)::text FROM insight.entry AS e
WHERE e.party_id = $1 AND e.account_id = $2 LIMIT 1
