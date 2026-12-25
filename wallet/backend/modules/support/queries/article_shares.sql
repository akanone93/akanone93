-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT article, version, count(*) FILTER (WHERE helped), count(*)
FROM support.article_feedback GROUP BY article, version ORDER BY article, version LIMIT 500
