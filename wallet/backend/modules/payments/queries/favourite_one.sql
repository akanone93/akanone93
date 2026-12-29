-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT f.id, f.number_masked, f.nickname_ref, f.operator_code
FROM payment.favourite f
WHERE f.party_id = $1 AND f.number_hash = $2 AND NOT f.removed
LIMIT 1
