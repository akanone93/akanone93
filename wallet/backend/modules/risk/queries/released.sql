-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT covered FROM risk.case_file
WHERE subject = $1 AND kind = 'held_movement' AND result = 'release' AND state = 'decided'
    AND amount IS NOT DISTINCT FROM $2::bigint AND payee IS NOT DISTINCT FROM $3::text
ORDER BY at DESC LIMIT 1
