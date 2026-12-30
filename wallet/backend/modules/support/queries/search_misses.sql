-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT language, query, sum(count)::bigint FROM support.search_miss
GROUP BY language, query ORDER BY 3 DESC, language, query LIMIT 100
