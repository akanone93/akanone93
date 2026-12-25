-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id FROM risk.case_file
WHERE kind = 'held_movement' AND state <> 'decided' AND NOT stays
    AND due_at <= transaction_timestamp()
ORDER BY due_at LIMIT $1
