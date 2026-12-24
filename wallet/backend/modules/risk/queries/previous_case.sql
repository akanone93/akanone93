-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id FROM risk.case_file WHERE subject = $1 AND kind = $2 AND state = 'decided'
ORDER BY at DESC LIMIT 1
