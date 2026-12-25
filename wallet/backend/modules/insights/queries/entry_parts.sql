-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT p.entry_id::text, p.category, p.amount FROM insight.part AS p
WHERE p.party_id = $1 AND p.entry_id = ANY ($2::text[]::uuid[])
ORDER BY p.entry_id, p.position LIMIT 2000
