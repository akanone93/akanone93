-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT kind, reference, added_by, added_at FROM risk.evidence WHERE case_id = $1
ORDER BY id LIMIT 500
