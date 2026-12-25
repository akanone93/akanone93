-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(sum(r.total) FILTER (WHERE r.kind = 'sale'), 0)::bigint,
    coalesce(sum(r.total) FILTER (WHERE r.kind = 'category'), 0)::bigint
FROM reach.refusal_count AS r
WHERE r.window_code = $1 AND r.day BETWEEN $2::text::date AND $3::text::date LIMIT 1
