-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT original_id, party_id, currency, amount, opened_at, result_code, paid_by
FROM support.receiver_claim WHERE movement_id = $1 LIMIT 1
