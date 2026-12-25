-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT f.id, f.number_masked, f.nickname_ref, f.operator_code
FROM payment.favourite f
WHERE f.party_id = $1 AND NOT f.removed
ORDER BY f.created_at DESC, f.id LIMIT 100
