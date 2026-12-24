-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.rating AS r (party, rating, state, points, factors, set_by, review_at, floor,
    raised_by, first_staff, second_staff, lifted_at)
VALUES ($1, $2, $3, $4, $5, $6, current_date + $7::int, $8, $9, $10, $11,
    CASE WHEN $12 THEN transaction_timestamp() END)
ON CONFLICT (party) DO UPDATE SET rating = excluded.rating, state = excluded.state,
    points = excluded.points, factors = excluded.factors, set_by = excluded.set_by,
    review_at = excluded.review_at, floor = excluded.floor, raised_by = excluded.raised_by,
    first_staff = excluded.first_staff, second_staff = excluded.second_staff,
    lifted_at = coalesce(excluded.lifted_at, r.lifted_at)
RETURNING review_at::text
