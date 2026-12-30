-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id, due_at FROM risk.case_file
WHERE subject = $1 AND kind = $2 AND state <> 'decided' LIMIT 1
