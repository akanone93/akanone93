-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, transaction_timestamp() >= created_at + (due_at - created_at) * 0.8
FROM risk.suspicion_report
WHERE state IN ('prepared', 'approved') AND (
    NOT told_half AND transaction_timestamp() >= created_at + (due_at - created_at) * 0.5
    OR NOT told_most AND transaction_timestamp() >= created_at + (due_at - created_at) * 0.8)
ORDER BY created_at LIMIT $1
