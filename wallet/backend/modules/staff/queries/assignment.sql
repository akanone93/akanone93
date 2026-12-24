-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id, a.person_id, a.role_code, a.units, a.places, a.step_units, a.step_currency,
    to_char(a.from_date, 'YYYY-MM-DD'), to_char(a.until_date, 'YYYY-MM-DD'), a.ended_at IS NOT NULL
FROM staff.assignment AS a WHERE a.id = $1
LIMIT 1
