-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT coalesce(a.review_of IS NULL AND a.refused_at + make_interval(days => $2)
        > transaction_timestamp(), false),
    EXISTS (SELECT 1 FROM lending.application AS r WHERE r.review_of = a.id)
FROM lending.application AS a WHERE a.id = $1 LIMIT 1
