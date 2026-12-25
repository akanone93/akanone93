-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.auto_run SET state = 'submitted', attempt = attempt + 1, purchase_id = $2,
    answer = NULL
WHERE id = $1 AND state = 'noticed'
