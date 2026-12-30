-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT warning, to_char(date_trunc('week', shown_at), 'YYYY-MM-DD'), count(*),
    count(*) FILTER (WHERE answer = 'stopped'),
    count(*) FILTER (WHERE answer = 'told_by_someone'),
    count(*) FILTER (WHERE answer = 'goes_on'),
    count(*) FILTER (WHERE quote_id = ANY($3))
FROM trust.warning_answer
WHERE shown_at >= coalesce($1::text::date, current_date - 7)
    AND shown_at < coalesce($2::text::date, current_date) + 1
GROUP BY warning, date_trunc('week', shown_at)
ORDER BY 2, warning LIMIT 100
