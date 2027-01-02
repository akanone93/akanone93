-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT movement_id, party_id, result_code IS NOT NULL FROM support.receiver_claim
WHERE queued = 0 OR (queued = 1 AND result_code IS NOT NULL)
ORDER BY opened_at, movement_id LIMIT 100
