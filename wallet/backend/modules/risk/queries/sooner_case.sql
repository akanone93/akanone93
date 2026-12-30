-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE risk.case_file SET due_at = transaction_timestamp() + $2::bigint * interval '1 second',
    revision = revision + 1
WHERE id = $1 AND state NOT IN ('decided', 'waiting')
    AND due_at > transaction_timestamp() + $2::bigint * interval '1 second'
