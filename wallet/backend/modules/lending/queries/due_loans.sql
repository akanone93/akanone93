-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT l.id FROM lending.loan AS l
WHERE l.state IN ('active', 'overdue', 'restructured')
    AND (l.day_done IS NULL OR l.day_done < $1::text::date)
    AND l.disbursed_on <= $1::text::date AND l.id > $2
ORDER BY l.id LIMIT $3
