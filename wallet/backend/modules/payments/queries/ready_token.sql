-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.token SET state = 'ready', sealed = $2, units = $3, unit = $4, deductions = $5,
    ready_at = transaction_timestamp(),
    delete_after = transaction_timestamp() + make_interval(secs => $6::bigint)
WHERE purchase_id = $1 AND state IN ('awaited', 'missing')
