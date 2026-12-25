-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute SET
    credit_asked_at = coalesce(credit_asked_at, transaction_timestamp()),
    credit_late_at = CASE WHEN $2 THEN transaction_timestamp() END
WHERE id = $1
