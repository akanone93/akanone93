-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT coalesce(sum(e.amount), 0)::bigint FROM savings.goal_entry AS e
WHERE e.goal_id = $1 AND e.business_date > $2::text::date
LIMIT 1
