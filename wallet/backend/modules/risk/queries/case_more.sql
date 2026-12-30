-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT parties, amount, release_limit, prepared_by,
    NOT stays AND due_at <= transaction_timestamp()
FROM risk.case_file WHERE id = $1 LIMIT 1
