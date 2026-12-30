-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.kept_amount (movement_id, report_id, approval_id, content, request, device_id,
    session_id, keep_window, keep_time, per_reporter, receiver_id, wallet_id, check_at)
SELECT p.movement_id, p.report_id, $3, $4, $5, $6, $7, $8, $9, $10, p.payee_id, p.wallet_id,
    transaction_timestamp() + $9::integer * interval '1 second'
FROM trust.report_payment AS p
WHERE p.report_id = $1 AND p.movement_id = ANY($2)
    AND NOT EXISTS (SELECT 1 FROM trust.kept_amount AS k WHERE k.movement_id = p.movement_id)
    AND trust.may_keep(p.report_id, p.movement_id, $8, $10)
RETURNING movement_id
