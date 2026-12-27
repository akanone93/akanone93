-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.auto_pay SET source_kind = $2, source_id = $3, amount_limit = $4,
    mandate_id = $5, approval_id = $6, looked_on = NULL
WHERE id = $1 AND state <> 'cancelled'
