-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The number of lines and the first one that breaks the rule; a line without the value that
-- the rule looks at breaks it.
SELECT count(*), min(n) FILTER (WHERE
    ($2 = 'no_negative' AND (amount IS NULL OR amount < 0))
    OR ($2 = 'no_category' AND (category IS NULL OR category = $3)))
FROM report.run_line
WHERE run_id = $1
LIMIT 1
