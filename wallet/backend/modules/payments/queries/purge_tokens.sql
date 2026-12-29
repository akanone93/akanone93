-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.token SET sealed = NULL
WHERE purchase_id IN (SELECT q.purchase_id FROM payment.token q
    WHERE q.sealed IS NOT NULL AND q.delete_after <= transaction_timestamp()
    ORDER BY q.delete_after LIMIT $1)
