-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(bool_and(d.reason_code = 'SCREENING_UNCLEAR'
    AND cardinality(d.rules) = 0), false)
FROM (SELECT reason_code, rules FROM risk.decision
    WHERE subject = $1 AND decision = 'hold' ORDER BY at DESC LIMIT 1) AS d
LIMIT 1
