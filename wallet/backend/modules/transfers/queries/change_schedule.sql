-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

UPDATE transfer.schedule SET payee_id = $2, target_wallet_id = $3, amount = $4,
    amount_limit = $5, approval_id = $6, mandate_id = $7, mandate_active = $8, etag = etag + 1
WHERE id = $1 AND mandate_id = $9 AND etag = $10 AND state IN ('active', 'paused')
