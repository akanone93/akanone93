-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.rating AS r (party, rating, state, points, set_by, review_at, before_match,
    restricted)
VALUES ($1, 'prohibited', 'current', 100, 'screening', current_date + $2::int, 'none', false)
ON CONFLICT (party) DO UPDATE SET rating = 'prohibited', state = 'current',
    set_by = 'screening', restricted = false,
    before_match = CASE WHEN r.set_by = 'screening' THEN r.before_match ELSE r.rating END
