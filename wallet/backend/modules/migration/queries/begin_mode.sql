-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO migration.mode_change AS m (run_id, attempt, first_staff, second_staff, state)
VALUES ($1, $2, $3, $4, 'comparing')
ON CONFLICT (run_id) DO UPDATE SET attempt = excluded.attempt,
    first_staff = excluded.first_staff, second_staff = excluded.second_staff
WHERE m.state = 'comparing'
