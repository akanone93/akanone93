-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.rating_due (party)
SELECT r.party FROM risk.rating AS r WHERE r.review_at <= current_date
ORDER BY r.review_at, r.party LIMIT $1
ON CONFLICT (party) DO UPDATE SET done = false
