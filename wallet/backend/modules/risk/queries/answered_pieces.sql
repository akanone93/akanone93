-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT 1 FROM risk.evidence WHERE case_id = $1 AND added_by = $2)
LIMIT 1
