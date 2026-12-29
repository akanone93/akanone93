-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE support.dispute_money SET state = 'done', movement_id = $4,
    approved_by = coalesce(approved_by, $5),
    confirmed_at = CASE WHEN $6 THEN transaction_timestamp() END
WHERE dispute_id = $1 AND act = $2 AND round = $3
    AND (state = 'asked' OR (state = 'done' AND confirmed_at IS NULL AND movement_id = $4))
