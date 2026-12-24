-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT rating, state, points, factors, set_by, review_at::text, floor, raised_by
FROM risk.rating WHERE party = $1 LIMIT 1
