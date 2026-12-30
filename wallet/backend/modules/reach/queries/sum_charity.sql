-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT l.currency, sum(l.amount_minor)::bigint
FROM reach.late_amount AS l JOIN reach.sale AS s ON s.sale_id = l.sale_id
WHERE s.window_code = $1 AND l.day BETWEEN $2::text::date AND $3::text::date
GROUP BY l.currency ORDER BY l.currency LIMIT 200
